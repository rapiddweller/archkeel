// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! SQLite store probing, atomic building, and publication.

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use rusqlite::{Connection, ErrorCode, OpenFlags, OptionalExtension, ToSql, Transaction};

use crate::base_types::BaseTables;
use crate::base_write::write_base_rows;
use crate::code_types::{BaseIndex, CodeTables};
use crate::code_write::write_code_rows;
use crate::error::StoreError;
use crate::locks::{
    cache_usage, evict, lease_path, validate_store_plan_dir, SqlLock, EXCL_TIMEOUT_MS,
    READER_TIMEOUT_MS,
};
use crate::schema::{
    table_ddl, LayerKind, BASE_INDEXES, BASE_TABLES, BUILDER_LOCK, BUILDING_PREFIX, CODE_INDEXES,
    CODE_TABLES, CURRENT_STORE_FORMAT, PUBLISHER_LOCK, STORE_PAGE_SIZE,
};
use crate::types::{
    BaseStoreInput, ChangedInputs, CodeStoreInput, ProbeOutcome, SnapshotMeta, StoreIdentityCheck,
    StorePlan, StoreReceipt,
};

static BUILD_NONCE: AtomicU64 = AtomicU64::new(1);

struct TempBuildGuard(Option<PathBuf>);
impl Drop for TempBuildGuard {
    fn drop(&mut self) {
        if let Some(path) = self.0.take() {
            let _ = fs::remove_file(path);
        }
    }
}

fn incompat(reason: impl Into<String>) -> ProbeOutcome {
    ProbeOutcome::Incompatible {
        reason: reason.into(),
    }
}

/// Probe an immutable SQLite store at `plan.final_path` for `user_version`, `complete = 1`, and keys.
pub fn probe_store(
    plan: &StorePlan,
    expected: &StoreIdentityCheck<'_>,
) -> Result<ProbeOutcome, StoreError> {
    validate_store_plan_dir(&plan.cache_root, &plan.repo_hash, &plan.final_path)?;
    match fs::metadata(&plan.final_path) {
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(ProbeOutcome::Missing),
        Err(err) => return Err(err.into()),
        Ok(meta) if meta.len() == 0 => return Ok(incompat("empty store file")),
        Ok(_) => {}
    }
    let _guard = SqlLock::acquire(&lease_path(&plan.final_path)?, false, READER_TIMEOUT_MS)?;
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = match Connection::open_with_flags(&plan.final_path, flags) {
        Ok(conn) => conn,
        Err(_) if !plan.final_path.exists() => return Ok(ProbeOutcome::Missing),
        Err(err) => return Ok(incompat(format!("unreadable SQLite file: {err}"))),
    };
    let version = match conn.pragma_query_value(None, "user_version", |r| r.get::<_, u32>(0)) {
        Ok(v) => v,
        Err(err) => return Ok(incompat(format!("corrupt store header: {err}"))),
    };
    if version != CURRENT_STORE_FORMAT {
        return Ok(incompat(format!("unsupported store format {version}")));
    }
    let sql = "SELECT layer, evidence_key, decision_key, code_key, eval_build, root, \
               built_at_head, built_dirty FROM snapshot_meta WHERE complete = 1 LIMIT 1";
    let (layer, ev, dec, code, eval_b, root, head, dirty) = match conn.query_row(sql, [], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, Option<String>>(2)?,
            r.get::<_, Option<String>>(3)?,
            r.get::<_, Option<String>>(4)?,
            r.get::<_, String>(5)?,
            r.get::<_, Option<String>>(6)?,
            r.get::<_, Option<i64>>(7)?,
        ))
    }) {
        Ok(row) => row,
        Err(err) => {
            return Ok(incompat(format!(
                "incomplete or missing snapshot_meta: {err}"
            )))
        }
    };
    let sec_ok = match expected.layer {
        LayerKind::Base => dec.as_deref() == Some(expected.secondary_key),
        LayerKind::Code => code.as_deref() == Some(expected.secondary_key),
    };
    let eval_ok = expected
        .eval_build
        .is_none_or(|w| eval_b.as_deref() == Some(w));
    if layer != expected.layer.as_str()
        || ev != expected.evidence_key
        || root != expected.canonical_root
        || !sec_ok
        || !eval_ok
    {
        return Ok(incompat("store identity mismatch"));
    }
    let exit_code = if expected.layer == LayerKind::Base {
        conn.query_row(
            "SELECT exit_code FROM verification_summary LIMIT 1",
            [],
            |r| r.get::<_, i64>(0),
        )
        .optional()?
    } else {
        None
    };
    Ok(ProbeOutcome::Hit {
        user_version: version,
        built_at_head: head,
        built_dirty: dirty.map(|v| v != 0),
        exit_code,
    })
}

/// Compare live source digests with a complete Base snapshot for the same repository.
///
/// An unchanged inventory returns `Ok(None)`. An invalid or unreadable snapshot returns an error.
pub fn changed_inputs(
    path: &Path,
    root: &str,
    live: &BTreeMap<String, String>,
) -> Result<Option<ChangedInputs>, StoreError> {
    let _guard = SqlLock::acquire(&lease_path(path)?, false, READER_TIMEOUT_MS)?;
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let mut conn = Connection::open_with_flags(path, flags)?;
    let tx = conn.transaction()?;
    let version = tx.pragma_query_value(None, "user_version", |row| row.get::<_, u32>(0))?;
    if version != CURRENT_STORE_FORMAT {
        return Err(StoreError::InvalidInput(format!(
            "unsupported store format {version}"
        )));
    }
    let valid = tx
        .prepare(
            "SELECT format_version = ?1 AND layer = ?2 AND root = ?3 AND complete = 1 \
             FROM snapshot_meta",
        )?
        .query_one((version, LayerKind::Base.as_str(), root), |row| {
            row.get::<_, bool>(0)
        })?;
    if !valid {
        return Err(StoreError::InvalidInput(
            "snapshot is not a complete Base store for this repository".to_owned(),
        ));
    }

    // The merge needs the same UTF-8 byte order as the live BTreeMap.
    let mut stored = tx.prepare("SELECT path, digest FROM source ORDER BY path COLLATE BINARY")?;
    let mut rows = stored.query([])?;
    let mut live = live.iter().peekable();
    let mut first_path = None;
    let mut count = 0;
    let mut record = |path: &str| {
        first_path.get_or_insert_with(|| path.to_owned());
        count += 1;
    };
    while let Some(row) = rows.next()? {
        let path: String = row.get(0)?;
        let digest: String = row.get(1)?;
        while let Some((added, _)) =
            live.next_if(|(candidate, _)| candidate.as_str() < path.as_str())
        {
            record(added);
        }
        if live
            .next_if(|(candidate, _)| candidate.as_str() == path.as_str())
            .is_none_or(|(_, current)| current != &digest)
        {
            record(&path);
        }
    }
    for (added, _) in live {
        record(added);
    }
    Ok(first_path.map(|first_path| ChangedInputs { first_path, count }))
}

enum StorePayload<'a> {
    Base(&'a BaseTables),
    Code(&'a CodeTables),
}

impl StorePayload<'_> {
    fn layer(&self) -> LayerKind {
        match self {
            Self::Base(_) => LayerKind::Base,
            Self::Code(_) => LayerKind::Code,
        }
    }
}

/// Read Base element and relation keys with their stable call evidence under lease.
pub fn read_base_index(plan: &StorePlan) -> Result<BaseIndex, StoreError> {
    validate_store_plan_dir(&plan.cache_root, &plan.repo_hash, &plan.final_path)?;
    let _guard = SqlLock::acquire(&lease_path(&plan.final_path)?, false, READER_TIMEOUT_MS)?;
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(&plan.final_path, flags)?;
    let mut index = BaseIndex::default();

    let mut stmt = conn.prepare("SELECT id FROM element")?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        index.element_ids.insert(row.get::<_, String>(0)?);
    }

    let mut stmt = conn.prepare(
        "SELECT id, resolution, target, source, kind, json_extract(body, '$.expression_evidence_id')
         FROM relation")?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let id = row.get::<_, String>(0)?;
        let resolution = row
            .get::<_, Option<String>>(1)?
            .as_deref()
            .map(crate::RelationResolution::try_from)
            .transpose()?;
        if row.get::<_, String>(4)? == crate::RelationKind::Call.as_str() {
            index.calls.insert(
                id.clone(),
                crate::code_types::BaseCall {
                    source: row.get(3)?,
                    target: row.get(2)?,
                    resolution,
                    expression_proof: row.get(5)?,
                    evidence: Vec::new(),
                },
            );
        }
        index.relation_ids.insert(id);
    }
    let mut stmt = conn.prepare(
        "SELECT relation_id, evidence_id FROM relation_evidence ORDER BY relation_id, seq",
    )?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        if let Some(call) = index.calls.get_mut(&row.get::<_, String>(0)?) {
            call.evidence.push(row.get(1)?);
        }
    }

    Ok(index)
}

/// Build and atomically publish a Base-layer store (`<decision_key>.sqlite3`).
pub fn write_base_store(
    plan: &StorePlan,
    input: BaseStoreInput<'_>,
) -> Result<StoreReceipt, StoreError> {
    publish_store(plan, &input.meta, StorePayload::Base(input.tables), || {
        Ok(())
    })
}

/// Build and atomically publish a Code-layer store (`<evidence_key>--code-<code_key>.sqlite3`).
pub fn write_code_store(
    plan: &StorePlan,
    input: CodeStoreInput<'_>,
    precheck: impl FnOnce() -> Result<(), StoreError>,
) -> Result<StoreReceipt, StoreError> {
    publish_store(
        plan,
        &input.meta,
        StorePayload::Code(input.tables),
        precheck,
    )
}

fn publish_store(
    plan: &StorePlan,
    meta: &SnapshotMeta<'_>,
    payload: StorePayload<'_>,
    precheck: impl FnOnce() -> Result<(), StoreError>,
) -> Result<StoreReceipt, StoreError> {
    validate_store_plan_dir(&plan.cache_root, &plan.repo_hash, &plan.final_path)?;
    let budget = plan.max_cache_bytes.min(plan.max_generation_bytes);
    if budget < STORE_PAGE_SIZE {
        return Err(StoreError::BudgetExhausted(
            "cache budget below one page".to_owned(),
        ));
    }
    let cache_root = &plan.cache_root;
    let parent = cache_root.join(&plan.repo_hash);
    fs::create_dir_all(&parent)?;
    let _builder = SqlLock::acquire(&parent.join(BUILDER_LOCK), true, EXCL_TIMEOUT_MS)?;
    for entry in fs::read_dir(&parent)? {
        let entry = entry?;
        if entry
            .file_name()
            .to_string_lossy()
            .starts_with(BUILDING_PREFIX)
        {
            let _ = fs::remove_file(entry.path());
        }
    }
    let layer = payload.layer();
    let nonce = BUILD_NONCE.fetch_add(1, Ordering::Relaxed);
    let temp = parent.join(format!(
        "{BUILDING_PREFIX}{}-{nonce}.sqlite3",
        std::process::id()
    ));
    let mut guard = TempBuildGuard(Some(temp.clone()));
    build_temp_db(&temp, budget, meta, payload)?;
    precheck()?;
    let _publisher = SqlLock::acquire(&cache_root.join(PUBLISHER_LOCK), true, EXCL_TIMEOUT_MS)?;
    let temp_size = fs::metadata(&temp)?.len();
    // Replacing an existing store frees its bytes atomically, so exclude it from needed.
    let existing_size = match fs::metadata(&plan.final_path) {
        Ok(meta) => meta.len(),
        Err(err) if err.kind() == ErrorKind::NotFound => 0,
        Err(err) => return Err(err.into()),
    };
    // Reuse a valid immutable store already published by a concurrent builder without taking an
    // exclusive lease lock that would block on active readers.
    if existing_size > 0 && existing_size <= budget && matches_existing_store(plan, meta, layer)? {
        return Ok(StoreReceipt {
            path: plan.final_path.clone(),
            bytes: existing_size,
            reclaimed_bytes: 0,
            user_version: CURRENT_STORE_FORMAT,
        });
    }
    let needed = cache_usage(cache_root)?
        .saturating_sub(existing_size)
        .saturating_add(temp_size)
        .saturating_sub(plan.max_cache_bytes);
    let reclaimed = if needed > 0 {
        evict(cache_root, &plan.final_path, needed)?
    } else {
        0
    };
    if reclaimed < needed {
        return Err(StoreError::BudgetExhausted(format!(
            "needed {needed} bytes, reclaimed {reclaimed}"
        )));
    }
    let _target = plan
        .final_path
        .exists()
        .then(|| SqlLock::acquire(&lease_path(&plan.final_path)?, true, EXCL_TIMEOUT_MS))
        .transpose()?;
    fs::rename(&temp, &plan.final_path)?;
    guard.0 = None;
    Ok(StoreReceipt {
        path: plan.final_path.clone(),
        bytes: temp_size,
        reclaimed_bytes: reclaimed,
        user_version: CURRENT_STORE_FORMAT,
    })
}

fn matches_existing_store(
    plan: &StorePlan,
    meta: &SnapshotMeta<'_>,
    layer: LayerKind,
) -> Result<bool, StoreError> {
    let Some(secondary_key) = (match layer {
        LayerKind::Base => meta.decision_key,
        LayerKind::Code => meta.code_key,
    }) else {
        return Ok(false);
    };
    let check = StoreIdentityCheck {
        canonical_root: meta.root,
        layer,
        evidence_key: meta.evidence_key,
        secondary_key,
        eval_build: meta.eval_build,
    };
    Ok(matches!(
        probe_store(plan, &check)?,
        ProbeOutcome::Hit {
            built_at_head,
            built_dirty,
            ..
        } if built_at_head.as_deref() == meta.built_at_head && built_dirty == meta.built_dirty
    ))
}

fn build_temp_db(
    temp: &Path,
    budget: u64,
    meta: &SnapshotMeta<'_>,
    payload: StorePayload<'_>,
) -> Result<(), StoreError> {
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE;
    let mut conn = Connection::open_with_flags(temp, flags)?;
    let max_pages = budget.checked_div(STORE_PAGE_SIZE).unwrap_or(0);
    conn.execute_batch(&format!(
        "PRAGMA page_size={STORE_PAGE_SIZE};PRAGMA max_page_count={max_pages};\
         PRAGMA journal_mode=MEMORY;PRAGMA temp_store=MEMORY;"
    ))?;
    let tx = conn.transaction()?;
    let layer = payload.layer();
    let res = (|| -> Result<(), StoreError> {
        let indexes = match payload {
            StorePayload::Base(t) => {
                for spec in BASE_TABLES {
                    tx.execute_batch(&table_ddl(*spec))?;
                }
                write_base_rows(&tx, t)?;
                BASE_INDEXES
            }
            StorePayload::Code(t) => {
                for spec in CODE_TABLES {
                    tx.execute_batch(&table_ddl(*spec))?;
                }
                write_code_rows(&tx, t)?;
                CODE_INDEXES
            }
        };
        for index in indexes {
            tx.execute_batch(index)?;
        }
        insert_snapshot_meta(&tx, layer, meta)?;
        tx.pragma_update(None, "user_version", CURRENT_STORE_FORMAT)?;
        Ok(())
    })();
    if let Err(err) = res {
        return Err(map_build_err(&tx, layer, budget, err));
    }
    tx.commit()
        .map_err(|e| map_build_err(&conn, layer, budget, e.into()))?;
    drop(conn);
    OpenOptions::new()
        .read(true)
        .write(true)
        .open(temp)?
        .sync_all()?;
    Ok(())
}

fn map_build_err(conn: &Connection, layer: LayerKind, budget: u64, err: StoreError) -> StoreError {
    if matches!(&err, StoreError::Sqlite(rusqlite::Error::SqliteFailure(f, _)) if f.code == ErrorCode::DiskFull)
    {
        // SQLite returns SQLITE_FULL for both max_page_count and ENOSPC, and auto-rolls back INSERTs.
        let pages = conn
            .pragma_query_value(None, "page_count", |r| r.get::<_, i64>(0))
            .unwrap_or(0);
        let confirmed = u64::try_from(pages).is_ok_and(|p| p >= budget / STORE_PAGE_SIZE);
        return StoreError::SizeLimitExceeded(layer.as_str(), budget, confirmed);
    }
    err
}

fn insert_snapshot_meta(
    tx: &Transaction<'_>,
    layer: LayerKind,
    m: &SnapshotMeta<'_>,
) -> Result<(), StoreError> {
    let layer_word = layer.as_str();
    let kind_word = m.artifact_kind.as_str();
    let dirty = m.built_dirty.map(i64::from);
    let lims = i64::from(m.limitations_recorded);
    let sys_mode = i64::from(m.system_mode);
    let values: [&dyn ToSql; 18] = [
        &CURRENT_STORE_FORMAT,
        &layer_word,
        &kind_word,
        &m.evidence_key,
        &m.decision_key,
        &m.code_key,
        &m.compiler_evidence_key,
        &m.eval_build,
        &m.root,
        &m.contract_revision,
        &m.contract_digest,
        &m.built_at_head,
        &dirty,
        &m.system_id,
        &m.system_name,
        &lims,
        &m.config_path,
        &sys_mode,
    ];
    tx.execute(
        "INSERT INTO snapshot_meta VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, 1)",
        values.as_slice(),
    )?;
    Ok(())
}
