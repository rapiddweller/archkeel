// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Schema DDL and Python `store_schema.py` drift tests.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use archkeel_store::{
    schema_python_module, write_base_store, write_code_store, ArtifactKind, BaseStoreInput,
    CodeStoreInput, SnapshotMeta, StoreError, StorePlan, CURRENT_STORE_FORMAT,
};
use rusqlite::Connection;

static TEST_SEQ: AtomicU64 = AtomicU64::new(1);

struct TempRoot(PathBuf);

impl TempRoot {
    fn new(prefix: &str) -> std::io::Result<Self> {
        let id = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "archkeel-store-{prefix}-{}-{id}",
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

fn store_schema_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../archkeel/exchange/store_schema.py")
}

#[test]
fn the_committed_store_schema_equals_the_generated_python_module() {
    let actual = fs::read_to_string(store_schema_path()).unwrap_or_default();
    assert_eq!(
        actual,
        schema_python_module(),
        "store_schema.py drifted; regenerate with `cargo test --locked -p archkeel-store -- --ignored write_store_schema`"
    );
}

#[test]
#[ignore = "writes src/archkeel/exchange/store_schema.py; run after a store schema change"]
fn write_store_schema() {
    fs::write(store_schema_path(), schema_python_module()).expect("write store_schema.py");
}

fn write_sample_stores(
    root: &Path,
    repo_hash: &str,
    ev_key: &str,
    dec_key: &str,
    code_key: &str,
) -> Result<(PathBuf, PathBuf), StoreError> {
    let base_path = root.join(repo_hash).join(format!("{dec_key}.sqlite3"));
    let code_path = root
        .join(repo_hash)
        .join(format!("{ev_key}--code-{code_key}.sqlite3"));
    let base_plan = StorePlan {
        cache_root: root.to_path_buf(),
        repo_hash: repo_hash.to_owned(),
        final_path: base_path.clone(),
        max_cache_bytes: 64 * 1024 * 1024,
        max_generation_bytes: 32 * 1024 * 1024,
    };
    let code_plan = StorePlan {
        final_path: code_path.clone(),
        ..base_plan.clone()
    };
    write_base_store(
        &base_plan,
        BaseStoreInput {
            meta: SnapshotMeta {
                artifact_kind: ArtifactKind::Verification,
                evidence_key: ev_key,
                decision_key: Some(dec_key),
                code_key: None,
                compiler_evidence_key: Some("comp-1"),
                eval_build: Some("eval-1"),
                root: "/repo",
                contract_revision: Some("rev-1"),
                contract_digest: Some("cdig-1"),
                built_at_head: Some("0123456789abcdef"),
                built_dirty: Some(false),
                system_id: Some("archkeel"),
                system_name: Some("Archkeel"),
                limitations_recorded: true,
            },
        },
        || Ok(()),
    )?;
    write_code_store(
        &code_plan,
        CodeStoreInput {
            meta: SnapshotMeta {
                artifact_kind: ArtifactKind::Verification,
                evidence_key: ev_key,
                decision_key: None,
                code_key: Some(code_key),
                compiler_evidence_key: None,
                eval_build: None,
                root: "/repo",
                contract_revision: None,
                contract_digest: None,
                built_at_head: Some("0123456789abcdef"),
                built_dirty: Some(false),
                system_id: None,
                system_name: None,
                limitations_recorded: false,
            },
        },
        || Ok(()),
    )?;
    Ok((base_path, code_path))
}

#[test]
fn base_and_code_stores_create_bounded_schema_without_frame_and_support_attach() {
    let tmp = TempRoot::new("schema").expect("create temp dir");
    let (base_path, code_path) = write_sample_stores(
        tmp.path(),
        &"a".repeat(64),
        &"b".repeat(64),
        &"c".repeat(64),
        &"d".repeat(64),
    )
    .expect("write sample stores");
    let conn = Connection::open(&base_path).expect("open base store");
    let frame_count: i64 = conn
        .query_row(
            "SELECT count(*) FROM sqlite_schema WHERE name = 'frame'",
            [],
            |r| r.get(0),
        )
        .expect("query frame absence");
    assert_eq!(frame_count, 0, "no raw frame table may exist");

    let (head, comp_key, complete, fmt): (String, String, i64, u32) = conn
        .query_row(
            "SELECT built_at_head, compiler_evidence_key, complete, format_version FROM snapshot_meta",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .expect("read snapshot_meta");
    assert_eq!(head, "0123456789abcdef");
    assert_eq!(comp_key, "comp-1");
    assert_eq!(complete, 1);
    assert_eq!(fmt, CURRENT_STORE_FORMAT);

    conn.execute(
        "INSERT INTO element(id, name, kind, parent, body) VALUES ('e1', 'fn_a', 'function', 'm1', '{}')",
        [],
    )
    .expect("insert base element");
    conn.execute(
        "INSERT INTO relation(id, source, target, kind, body) VALUES ('r1', 'e1', NULL, 'call', '{}')",
        [],
    )
    .expect("insert base relation");

    conn.execute(
        "ATTACH DATABASE ?1 AS code",
        [code_path.to_str().expect("utf8 path")],
    )
    .expect("attach code store");
    for table in [
        "code_file",
        "code_file_gap",
        "code_body",
        "code_element",
        "code_relation",
        "code_superseded_relation",
        "code_navigation",
    ] {
        let count: i64 = conn
            .query_row(
                "SELECT count(*) FROM code.sqlite_schema WHERE type = 'table' AND name = ?1",
                [table],
                |r| r.get(0),
            )
            .expect("check code table");
        assert_eq!(count, 1, "missing code table {table}");
    }

    conn.execute(
        "INSERT INTO code.code_element(id, name, kind, parent, is_test, body) VALUES ('e2', 'test_a', 'function', 'm2', 1, '{}')",
        [],
    )
    .expect("insert code element");
    conn.execute(
        "INSERT INTO code.code_superseded_relation VALUES ('r1')",
        [],
    )
    .expect("insert superseded");
    conn.execute(
        "INSERT INTO code.code_relation(id, source, target, kind, resolution, body) VALUES ('r1', 'e1', 'e2', 'call', 'source_candidate', '{}')",
        [],
    )
    .expect("insert upgraded code relation");

    let total_elements: i64 = conn
        .query_row(
            "SELECT count(*) FROM (SELECT id FROM main.element UNION ALL SELECT id FROM code.code_element)",
            [],
            |r| r.get(0),
        )
        .expect("union elements");
    assert_eq!(total_elements, 2);

    let upgraded_target: String = conn
        .query_row(
            "SELECT target FROM (\
               SELECT id, target FROM main.relation r \
               WHERE NOT EXISTS (SELECT 1 FROM code.code_superseded_relation s WHERE s.id = r.id) \
               UNION ALL \
               SELECT id, target FROM code.code_relation\
             ) WHERE id = 'r1'",
            [],
            |r| r.get(0),
        )
        .expect("union relations");
    assert_eq!(upgraded_target, "e2");
}
