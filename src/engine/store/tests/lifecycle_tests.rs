// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Store lifecycle, lock order, `probe_store`, and eviction tests.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;

use archkeel_facts::identity::sha256_hex;
use archkeel_store::{
    lease_path, probe_store, write_base_store, ArtifactKind, BaseStoreInput, BaseTables, LayerKind,
    ProbeOutcome, SnapshotMeta, StoreError, StoreIdentityCheck, StorePlan, StoreReceipt,
    BUILDING_PREFIX, CURRENT_STORE_FORMAT, STORE_PAGE_SIZE,
};
use rusqlite::Connection;

static TEST_SEQ: AtomicU64 = AtomicU64::new(1);

struct TempRoot(PathBuf);

impl TempRoot {
    fn new(prefix: &str) -> std::io::Result<Self> {
        let id = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "archkeel-store-lc-{prefix}-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn plan_for(cache_root: &Path, repo_hash: &str, name: &str, max_cache: u64) -> StorePlan {
    StorePlan {
        cache_root: cache_root.to_path_buf(),
        repo_hash: repo_hash.to_owned(),
        final_path: cache_root.join(repo_hash).join(name),
        max_cache_bytes: max_cache,
        max_generation_bytes: max_cache,
    }
}

fn plan_on_another_lease(
    first: &StorePlan,
) -> Result<(StorePlan, String), Box<dyn std::error::Error>> {
    // A lease protects a slot. Different file names can share it.
    let slot = lease_path(&first.final_path)?;
    let mut second = first.clone();
    for index in 0..=u8::MAX {
        let key = format!("b{index:063x}");
        second.final_path.set_file_name(format!("{key}.sqlite3"));
        if lease_path(&second.final_path)? != slot {
            return Ok((second, key));
        }
    }
    Err("could not find two distinct lease slots".into())
}

fn sample_meta<'a>(ev: &'a str, dec: Option<&'a str>, code: Option<&'a str>) -> SnapshotMeta<'a> {
    SnapshotMeta {
        artifact_kind: ArtifactKind::Verification,
        evidence_key: ev,
        decision_key: dec,
        code_key: code,
        compiler_evidence_key: Some("comp-key"),
        eval_build: Some("eval-v1"),
        root: "/workspace/repo",
        contract_revision: Some("rev-1"),
        contract_digest: Some("cdig-1"),
        built_at_head: Some("deadbeef"),
        built_dirty: Some(true),
        system_id: Some("sys"),
        system_name: Some("System"),
        limitations_recorded: true,
        config_path: "archkeel.toml",
        system_mode: false,
    }
}

fn write_empty_base(
    plan: &StorePlan,
    ev: &str,
    dec: Option<&str>,
) -> Result<StoreReceipt, StoreError> {
    let empty = BaseTables::default();
    write_base_store(
        plan,
        BaseStoreInput {
            meta: sample_meta(ev, dec, None),
            tables: &empty,
        },
    )
}

fn acquire_shared_lease(store_path: &Path) -> Result<Connection, Box<dyn std::error::Error>> {
    let lock_path = lease_path(store_path)?;
    if let Some(parent) = lock_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let conn = Connection::open(&lock_path)?;
    conn.pragma_update(None, "journal_mode", "MEMORY")?;
    conn.execute_batch("BEGIN")?;
    conn.query_row("SELECT count(*) FROM sqlite_schema", [], |_| Ok(()))?;
    Ok(conn)
}

#[test]
fn probe_store_rejects_missing_empty_corrupt_wrong_version_incomplete_and_mismatched() {
    let tmp = TempRoot::new("probe").expect("create temp dir");
    let repo_hash = "1".repeat(64);
    let ev = "2".repeat(64);
    let dec = "3".repeat(64);
    let plan = plan_for(tmp.path(), &repo_hash, &format!("{dec}.sqlite3"), 16 << 20);
    let check = StoreIdentityCheck {
        canonical_root: "/workspace/repo",
        layer: LayerKind::Base,
        evidence_key: &ev,
        secondary_key: &dec,
        eval_build: Some("eval-v1"),
    };

    assert_eq!(
        probe_store(&plan, &check).expect("missing"),
        ProbeOutcome::Missing
    );

    fs::create_dir_all(plan.final_path.parent().expect("parent")).expect("mkdir");
    fs::write(&plan.final_path, b"").expect("empty file");
    assert!(matches!(
        probe_store(&plan, &check).expect("empty"),
        ProbeOutcome::Incompatible { .. }
    ));

    fs::write(&plan.final_path, b"not a sqlite file").expect("corrupt");
    assert!(matches!(
        probe_store(&plan, &check).expect("corrupt"),
        ProbeOutcome::Incompatible { .. }
    ));

    let _ = fs::remove_file(&plan.final_path);
    {
        let conn = Connection::open(&plan.final_path).expect("open wrong version");
        conn.pragma_update(None, "user_version", CURRENT_STORE_FORMAT - 1)
            .expect("set old version");
    }
    assert!(matches!(
        probe_store(&plan, &check).expect("wrong version"),
        ProbeOutcome::Incompatible { .. }
    ));

    let _ = fs::remove_file(&plan.final_path);
    {
        let conn = Connection::open(&plan.final_path).expect("open incomplete");
        conn.execute_batch(
            "CREATE TABLE snapshot_meta(layer TEXT, evidence_key TEXT, decision_key TEXT, \
             code_key TEXT, eval_build TEXT, root TEXT, built_at_head TEXT, built_dirty INTEGER, \
             complete INTEGER); \
             INSERT INTO snapshot_meta VALUES ('base', 'x', 'y', NULL, 'eval-v1', '/workspace/repo', 'h', 0, 0);",
        )
        .expect("seed incomplete");
        conn.pragma_update(None, "user_version", CURRENT_STORE_FORMAT)
            .expect("set current version");
    }
    assert!(matches!(
        probe_store(&plan, &check).expect("incomplete"),
        ProbeOutcome::Incompatible { .. }
    ));

    let _ = fs::remove_file(&plan.final_path);
    write_base_store(
        &plan,
        BaseStoreInput {
            meta: sample_meta(&ev, Some(&dec), None),
            tables: &BaseTables::default(),
        },
    )
    .expect("write valid base");

    assert_eq!(
        probe_store(&plan, &check).expect("hit"),
        ProbeOutcome::Hit {
            user_version: CURRENT_STORE_FORMAT,
            built_at_head: Some("deadbeef".to_owned()),
            built_dirty: Some(true),
            exit_code: None,
        }
    );

    let wrong_eval = StoreIdentityCheck {
        eval_build: Some("eval-v2"),
        ..check
    };
    assert!(matches!(
        probe_store(&plan, &wrong_eval).expect("wrong eval"),
        ProbeOutcome::Incompatible { .. }
    ));

    let wrong_layer = StoreIdentityCheck {
        layer: LayerKind::Code,
        ..check
    };
    assert!(matches!(
        probe_store(&plan, &wrong_layer).expect("wrong layer"),
        ProbeOutcome::Incompatible { .. }
    ));
}

#[test]
fn failed_build_and_crash_cleanup_leave_zero_building_files() {
    let tmp = TempRoot::new("crash").expect("create temp dir");
    let repo_hash = "4".repeat(64);
    let ev = "5".repeat(64);
    let dec = "6".repeat(64);
    let mut plan = plan_for(tmp.path(), &repo_hash, &format!("{dec}.sqlite3"), 16 << 20);
    // One SQLite page cannot fit all DDL tables, forcing mid-build failure after temp creation.
    plan.max_generation_bytes = STORE_PAGE_SIZE;
    let repo_dir = plan.final_path.parent().expect("repo dir");
    fs::create_dir_all(repo_dir).expect("mkdir");
    let stale = repo_dir.join(format!("{BUILDING_PREFIX}99999-1.sqlite3"));
    fs::write(&stale, b"crashed partial bytes").expect("seed stale building file");

    let err = write_base_store(
        &plan,
        BaseStoreInput {
            meta: sample_meta(&ev, Some(&dec), None),
            tables: &BaseTables::default(),
        },
    )
    .expect_err("page budget failure must abort publication");
    assert!(matches!(err, StoreError::Sqlite(_)));
    assert!(!plan.final_path.exists());

    let leftover: Vec<_> = fs::read_dir(repo_dir)
        .expect("read repo dir")
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(BUILDING_PREFIX))
        .collect();
    assert!(
        leftover.is_empty(),
        "found leftover .building-* files: {leftover:?}"
    );
}

#[test]
fn rejects_store_plan_with_mismatched_cache_root_or_repo_hash() {
    let tmp = TempRoot::new("plan-dir").expect("create temp dir");
    let repo_hash = "a".repeat(64);
    let dec = "b".repeat(64);
    let bad_path_plan = StorePlan {
        cache_root: tmp.path().to_path_buf(),
        repo_hash: repo_hash.clone(),
        final_path: tmp.path().join("other").join(format!("{dec}.sqlite3")),
        max_cache_bytes: 16 << 20,
        max_generation_bytes: 16 << 20,
    };
    let check = StoreIdentityCheck {
        canonical_root: "/workspace/repo",
        layer: LayerKind::Base,
        evidence_key: &dec,
        secondary_key: &dec,
        eval_build: None,
    };
    assert!(matches!(
        probe_store(&bad_path_plan, &check).expect_err("probe must validate final_path"),
        StoreError::InvalidInput(_)
    ));
    assert!(matches!(
        write_base_store(
            &bad_path_plan,
            BaseStoreInput {
                meta: sample_meta(&dec, Some(&dec), None),
                tables: &BaseTables::default(),
            },
        )
        .expect_err("write must validate final_path"),
        StoreError::InvalidInput(_)
    ));

    let bad_hash_plan = plan_for(tmp.path(), "not-hex", &format!("{dec}.sqlite3"), 16 << 20);
    assert!(matches!(
        probe_store(&bad_hash_plan, &check).expect_err("probe must validate repo_hash"),
        StoreError::InvalidInput(_)
    ));
}

#[test]
fn lease_path_uses_256_slots_at_cache_root_matching_python_store() {
    let tmp = TempRoot::new("lease").expect("create temp dir");
    let repo_hash = "a".repeat(64);
    let key = "b".repeat(64);
    #[cfg(windows)]
    let root = std::path::absolute(tmp.path()).expect("ordinary Windows path");
    #[cfg(not(windows))]
    let root = tmp.path().canonicalize().expect("physical cache root");
    let store = root.join(&repo_hash).join(format!("{key}.sqlite3"));
    let lease = lease_path(&store).expect("lease path");
    let abs = std::path::absolute(&store).expect("abs");
    #[cfg(unix)]
    let bytes = std::os::unix::ffi::OsStrExt::as_bytes(abs.as_os_str());
    #[cfg(not(unix))]
    let owned = abs.to_string_lossy().into_owned().into_bytes();
    #[cfg(not(unix))]
    let bytes = owned.as_slice();
    let expected_slot = &sha256_hex(bytes)[..2];
    assert_eq!(lease, root.join(format!(".lease-{expected_slot}")));
}

#[test]
fn eviction_skips_leased_store_and_evicts_oldest_unleased_store() {
    let tmp = TempRoot::new("evict").expect("create temp dir");
    let repo_hash = "7".repeat(64);
    let ev = "8".repeat(64);
    let key_a = "a".repeat(64);
    let key_c = "c".repeat(64);

    let plan_a = plan_for(
        tmp.path(),
        &repo_hash,
        &format!("{key_a}.sqlite3"),
        16 << 20,
    );
    let receipt_a = write_empty_base(&plan_a, &ev, Some(&key_a)).expect("write store_a");
    let (plan_b, key_b) = plan_on_another_lease(&plan_a).expect("independent lease for store_b");
    let receipt_b = write_empty_base(&plan_b, &ev, Some(&key_b)).expect("write store_b");

    let _lease_a = acquire_shared_lease(&plan_a.final_path).expect("acquire lease");

    let tight_budget = receipt_a.bytes + receipt_b.bytes;
    let plan_c = StorePlan {
        final_path: tmp.path().join(&repo_hash).join(format!("{key_c}.sqlite3")),
        max_cache_bytes: tight_budget,
        max_generation_bytes: tight_budget,
        ..plan_a.clone()
    };
    let receipt_c =
        write_empty_base(&plan_c, &ev, Some(&key_c)).expect("write store_c under tight budget");

    assert!(
        plan_a.final_path.exists(),
        "leased store_a must not be evicted"
    );
    assert!(
        !plan_b.final_path.exists(),
        "unleased store_b must be evicted"
    );
    assert!(plan_c.final_path.exists(), "new store_c must be published");
    assert_eq!(receipt_c.reclaimed_bytes, receipt_b.bytes);
}

#[test]
fn eviction_returns_budget_exhausted_when_all_existing_stores_are_leased() {
    let tmp = TempRoot::new("exhaust").expect("create temp dir");
    let repo_hash = "9".repeat(64);
    let ev = "0".repeat(64);
    let key_a = "a".repeat(64);
    let key_b = "b".repeat(64);

    let plan_a = plan_for(
        tmp.path(),
        &repo_hash,
        &format!("{key_a}.sqlite3"),
        16 << 20,
    );
    let receipt_a = write_empty_base(&plan_a, &ev, Some(&key_a)).expect("write store_a");
    let _lease_a = acquire_shared_lease(&plan_a.final_path).expect("acquire lease");

    let plan_b = StorePlan {
        final_path: tmp.path().join(&repo_hash).join(format!("{key_b}.sqlite3")),
        max_cache_bytes: receipt_a.bytes + STORE_PAGE_SIZE,
        max_generation_bytes: receipt_a.bytes + STORE_PAGE_SIZE,
        ..plan_a.clone()
    };
    let err = write_empty_base(&plan_b, &ev, Some(&key_b))
        .expect_err("must refuse when leased store fills budget");
    assert!(matches!(err, StoreError::BudgetExhausted(_)));
    assert!(plan_a.final_path.exists());
    assert!(!plan_b.final_path.exists());
}

#[test]
fn concurrent_writers_serialize_under_builder_and_publisher_locks() {
    let tmp = TempRoot::new("concurrent").expect("create temp dir");
    let repo_hash = "e".repeat(64);
    let ev = "f".repeat(64);
    let dec = "c".repeat(64);
    let plan = plan_for(tmp.path(), &repo_hash, &format!("{dec}.sqlite3"), 16 << 20);

    thread::scope(|scope| {
        for _ in 0..2 {
            let p = plan.clone();
            let ev_ref = &ev;
            let dec_ref = &dec;
            scope.spawn(move || write_empty_base(&p, ev_ref, Some(dec_ref)));
        }
    });

    let check = StoreIdentityCheck {
        canonical_root: "/workspace/repo",
        layer: LayerKind::Base,
        evidence_key: &ev,
        secondary_key: &dec,
        eval_build: Some("eval-v1"),
    };
    assert!(matches!(
        probe_store(&plan, &check).expect("probe after concurrent writes"),
        ProbeOutcome::Hit { .. }
    ));
}

#[test]
fn overwriting_existing_store_does_not_double_count_against_cache_budget() {
    let tmp = TempRoot::new("overwrite-budget").expect("create temp dir");
    let repo_hash = "7".repeat(64);
    let ev_old = "1".repeat(64);
    let ev_new = "2".repeat(64);
    let dec = "c".repeat(64);

    let initial_plan = plan_for(tmp.path(), &repo_hash, &format!("{dec}.sqlite3"), 16 << 20);
    let first = write_empty_base(&initial_plan, &ev_old, Some(&dec)).expect("write initial store");

    // Tight budget permits one store (`first.bytes + STORE_PAGE_SIZE`) but not two copies (`2 * first.bytes`).
    let tight_plan = StorePlan {
        max_cache_bytes: first.bytes + STORE_PAGE_SIZE,
        max_generation_bytes: first.bytes + STORE_PAGE_SIZE,
        ..initial_plan
    };
    let second = write_empty_base(&tight_plan, &ev_new, Some(&dec))
        .expect("overwrite must subtract existing final_path size");
    assert_eq!(second.reclaimed_bytes, 0);
    assert!(tight_plan.final_path.exists());
}

#[test]
fn eviction_budget_exhausted_does_not_delete_earlier_unleased_stores() {
    let tmp = TempRoot::new("non-destructive-evict").expect("create temp dir");
    let repo_hash = "8".repeat(64);
    let ev = "0".repeat(64);
    let key_a = "a".repeat(64);
    let key_c = "c".repeat(64);

    let plan_a = plan_for(
        tmp.path(),
        &repo_hash,
        &format!("{key_a}.sqlite3"),
        16 << 20,
    );
    let receipt_a = write_empty_base(&plan_a, &ev, Some(&key_a)).expect("write unleased store_a");

    let (plan_b, key_b) = plan_on_another_lease(&plan_a).expect("independent lease for store_b");
    let receipt_b = write_empty_base(&plan_b, &ev, Some(&key_b)).expect("write leased store_b");
    let _lease_b = acquire_shared_lease(&plan_b.final_path).expect("hold shared lease on store_b");

    // Budget allows store_b + half of store_a, so evicting only store_a is still insufficient.
    let plan_c = StorePlan {
        final_path: tmp.path().join(&repo_hash).join(format!("{key_c}.sqlite3")),
        max_cache_bytes: receipt_b.bytes + (receipt_a.bytes / 2),
        max_generation_bytes: 16 << 20,
        ..plan_a.clone()
    };
    let err = write_empty_base(&plan_c, &ev, Some(&key_c))
        .expect_err("insufficient reclaimable bytes must fail cleanly");
    assert!(matches!(err, StoreError::BudgetExhausted(_)));
    assert!(
        plan_a.final_path.exists(),
        "unleased store_a must stay intact when BudgetExhausted fires"
    );
    assert!(plan_b.final_path.exists());
    assert!(!plan_c.final_path.exists());
}

#[test]
fn publish_reuses_complete_store_without_exclusive_lease() {
    let tmp = TempRoot::new("reuse-published").expect("create temp dir");
    let repo = "9".repeat(64);
    let ev = "1".repeat(64);
    let dec = "d".repeat(64);
    let plan = plan_for(tmp.path(), &repo, &format!("{dec}.sqlite3"), 16 << 20);
    let meta = sample_meta(&ev, Some(&dec), None);
    let first_tables = BaseTables::default();
    let first = write_base_store(
        &plan,
        BaseStoreInput {
            meta,
            tables: &first_tables,
        },
    )
    .expect("first publish");
    let marker = "first-scan-marker";
    {
        let conn = Connection::open(&plan.final_path).expect("open published store");
        conn.execute(
            "UPDATE snapshot_meta SET system_name = ?1 WHERE complete = 1",
            [marker],
        )
        .expect("set marker");
    }
    #[cfg(unix)]
    let inode_before = std::os::unix::fs::MetadataExt::ino(
        &fs::metadata(&plan.final_path).expect("metadata before"),
    );

    // Hold a shared read lease across the second publish to prove it takes no exclusive lease.
    let _lease = acquire_shared_lease(&plan.final_path).expect("hold shared lease");
    let second_tables = BaseTables::default();
    let second = write_base_store(
        &plan,
        BaseStoreInput {
            meta,
            tables: &second_tables,
        },
    )
    .expect("second publish reuses existing complete store");
    assert_eq!(second.path, first.path);
    assert_eq!(second.reclaimed_bytes, 0);
    assert_eq!(second.user_version, CURRENT_STORE_FORMAT);
    #[cfg(unix)]
    assert_eq!(
        std::os::unix::fs::MetadataExt::ino(
            &fs::metadata(&plan.final_path).expect("metadata after")
        ),
        inode_before
    );
    let conn = Connection::open(&plan.final_path).expect("reopen store");
    let saved: String = conn
        .query_row(
            "SELECT system_name FROM snapshot_meta WHERE complete = 1 LIMIT 1",
            [],
            |r| r.get(0),
        )
        .expect("read marker");
    assert_eq!(saved, marker);
}

#[test]
fn publish_replaces_store_when_git_head_or_dirty_differs() {
    let tmp = TempRoot::new("replace-revision").expect("create temp dir");
    let repo = "a".repeat(64);
    let ev = "2".repeat(64);
    let dec = "e".repeat(64);
    let plan = plan_for(tmp.path(), &repo, &format!("{dec}.sqlite3"), 16 << 20);
    let tables = BaseTables::default();
    let read_meta = |path: &Path| -> (Option<String>, Option<i64>) {
        let conn = Connection::open(path).expect("open store");
        conn.query_row(
            "SELECT built_at_head, built_dirty FROM snapshot_meta WHERE complete = 1 LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .expect("read git meta")
    };

    let mut old_head = sample_meta(&ev, Some(&dec), None);
    old_head.built_at_head = Some("old-head");
    old_head.built_dirty = Some(false);
    write_base_store(
        &plan,
        BaseStoreInput {
            meta: old_head,
            tables: &tables,
        },
    )
    .expect("write old head");
    assert_eq!(
        read_meta(&plan.final_path),
        (Some("old-head".to_owned()), Some(0))
    );

    let mut new_head = old_head;
    new_head.built_at_head = Some("new-head");
    write_base_store(
        &plan,
        BaseStoreInput {
            meta: new_head,
            tables: &tables,
        },
    )
    .expect("replace older git head");
    assert_eq!(
        read_meta(&plan.final_path),
        (Some("new-head".to_owned()), Some(0))
    );

    let mut dirty = new_head;
    dirty.built_dirty = Some(true);
    write_base_store(
        &plan,
        BaseStoreInput {
            meta: dirty,
            tables: &tables,
        },
    )
    .expect("replace dirty mismatch");
    assert_eq!(
        read_meta(&plan.final_path),
        (Some("new-head".to_owned()), Some(1))
    );
}
