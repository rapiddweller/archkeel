// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! SQLite store probing, atomic building, precheck gating, and publication.

use std::fs::{self, File};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use rusqlite::{Connection, OpenFlags, ToSql, Transaction};

use crate::error::StoreError;
use crate::locks::{
    cache_root_of, cache_usage, evict, lease_path, SqlLock, EXCL_TIMEOUT_MS, READER_TIMEOUT_MS,
};
use crate::schema::{
    table_ddl, LayerKind, TableSpec, BASE_INDEXES, BASE_TABLES, BUILDER_LOCK, BUILDING_PREFIX,
    CODE_INDEXES, CODE_TABLES, CURRENT_STORE_FORMAT, PUBLISHER_LOCK, STORE_PAGE_SIZE,
};
use crate::types::{
    BaseStoreInput, CodeStoreInput, ProbeOutcome, SnapshotMeta, StoreIdentityCheck, StorePlan,
    StoreReceipt,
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
    match fs::metadata(&plan.final_path) {
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(ProbeOutcome::Missing),
        Err(err) => return Err(err.into()),
        Ok(meta) if meta.len() == 0 => return Ok(incompat("empty store file")),
        Ok(_) => {}
    }
    let _guard = SqlLock::acquire(&lease_path(&plan.final_path)?, false, READER_TIMEOUT_MS)?;
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let Ok(conn) = Connection::open_with_flags(&plan.final_path, flags) else {
        return Ok(incompat("unreadable SQLite file"));
    };
    let Ok(version) = conn.pragma_query_value(None, "user_version", |r| r.get::<_, u32>(0)) else {
        return Ok(incompat("corrupt store header"));
    };
    if version != CURRENT_STORE_FORMAT {
        return Ok(incompat(format!("unsupported store format {version}")));
    }
    let sql = "SELECT layer, evidence_key, decision_key, code_key, eval_build, root, \
               built_at_head, built_dirty FROM snapshot_meta WHERE complete = 1 LIMIT 1";
    let Ok((layer, ev, dec, code, eval_b, root, head, dirty)) = conn.query_row(sql, [], |r| {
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
    }) else {
        return Ok(incompat("incomplete or missing snapshot_meta"));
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
    Ok(ProbeOutcome::Hit {
        user_version: version,
        built_at_head: head,
        built_dirty: dirty.map(|v| v != 0),
    })
}

/// Build and atomically publish a Base-layer store (`<decision_key>.sqlite3`).
pub fn write_base_store(
    plan: &StorePlan,
    input: BaseStoreInput<'_>,
    precheck: impl FnOnce() -> Result<(), StoreError>,
) -> Result<StoreReceipt, StoreError> {
    publish_store(plan, LayerKind::Base, &input.meta, precheck)
}

/// Build and atomically publish a Code-layer store (`<evidence_key>--code-<code_key>.sqlite3`).
pub fn write_code_store(
    plan: &StorePlan,
    input: CodeStoreInput<'_>,
    precheck: impl FnOnce() -> Result<(), StoreError>,
) -> Result<StoreReceipt, StoreError> {
    publish_store(plan, LayerKind::Code, &input.meta, precheck)
}

fn publish_store(
    plan: &StorePlan,
    layer: LayerKind,
    meta: &SnapshotMeta<'_>,
    precheck: impl FnOnce() -> Result<(), StoreError>,
) -> Result<StoreReceipt, StoreError> {
    let budget = plan.max_cache_bytes.min(plan.max_generation_bytes);
    if budget < STORE_PAGE_SIZE {
        return Err(StoreError::BudgetExhausted(
            "cache budget below one page".to_owned(),
        ));
    }
    let parent = plan
        .final_path
        .parent()
        .ok_or_else(|| StoreError::InvalidInput("store path has no parent".to_owned()))?;
    let cache_root = cache_root_of(&plan.final_path);
    fs::create_dir_all(&cache_root)?;
    fs::create_dir_all(parent)?;
    let _builder = SqlLock::acquire(&parent.join(BUILDER_LOCK), true, EXCL_TIMEOUT_MS)?;
    for entry in fs::read_dir(parent)? {
        let entry = entry?;
        if entry
            .file_name()
            .to_string_lossy()
            .starts_with(BUILDING_PREFIX)
        {
            let _ = fs::remove_file(entry.path());
        }
    }
    let nonce = BUILD_NONCE.fetch_add(1, Ordering::Relaxed);
    let temp = parent.join(format!(
        "{BUILDING_PREFIX}{}-{nonce}.sqlite3",
        std::process::id()
    ));
    let mut guard = TempBuildGuard(Some(temp.clone()));
    build_temp_db(&temp, budget, layer, meta)?;
    precheck()?;
    let _publisher = SqlLock::acquire(&cache_root.join(PUBLISHER_LOCK), true, EXCL_TIMEOUT_MS)?;
    let temp_size = fs::metadata(&temp)?.len();
    let needed = cache_usage(&cache_root)?
        .saturating_add(temp_size)
        .saturating_sub(plan.max_cache_bytes);
    let reclaimed = if needed > 0 {
        evict(&cache_root, &plan.final_path, needed)?
    } else {
        0
    };
    if reclaimed < needed {
        return Err(StoreError::BudgetExhausted(format!(
            "needed {needed} bytes, reclaimed {reclaimed}"
        )));
    }
    if plan.final_path.exists() {
        let _target = SqlLock::acquire(&lease_path(&plan.final_path)?, true, EXCL_TIMEOUT_MS)?;
        fs::rename(&temp, &plan.final_path)?;
    } else {
        fs::rename(&temp, &plan.final_path)?;
    }
    guard.0 = None;
    Ok(StoreReceipt {
        path: plan.final_path.clone(),
        bytes: temp_size,
        reclaimed_bytes: reclaimed,
        user_version: CURRENT_STORE_FORMAT,
    })
}

fn build_temp_db(
    temp: &Path,
    budget: u64,
    layer: LayerKind,
    meta: &SnapshotMeta<'_>,
) -> Result<(), StoreError> {
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE;
    let mut conn = Connection::open_with_flags(temp, flags)?;
    let max_pages = budget.checked_div(STORE_PAGE_SIZE).unwrap_or(0);
    conn.execute_batch(&format!(
        "PRAGMA page_size={STORE_PAGE_SIZE};PRAGMA max_page_count={max_pages};\
         PRAGMA journal_mode=MEMORY;PRAGMA temp_store=MEMORY;"
    ))?;
    let tx = conn.transaction()?;
    match layer {
        LayerKind::Base => apply_ddl(&tx, BASE_TABLES, BASE_INDEXES)?,
        LayerKind::Code => apply_ddl(&tx, CODE_TABLES, CODE_INDEXES)?,
    }
    insert_snapshot_meta(&tx, layer, meta)?;
    tx.pragma_update(None, "user_version", CURRENT_STORE_FORMAT)?;
    tx.commit()?;
    drop(conn);
    File::open(temp)?.sync_all()?;
    Ok(())
}

fn apply_ddl(
    tx: &Transaction<'_>,
    tables: &[TableSpec],
    indexes: &[&str],
) -> Result<(), StoreError> {
    for spec in tables {
        tx.execute_batch(&table_ddl(*spec))?;
    }
    for index in indexes {
        tx.execute_batch(index)?;
    }
    Ok(())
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
    let values: [&dyn ToSql; 16] = [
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
    ];
    tx.execute(
        "INSERT INTO snapshot_meta VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, 1)",
        values.as_slice(),
    )?;
    Ok(())
}
