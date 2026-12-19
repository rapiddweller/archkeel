// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Schema DDL and Python `store_schema.py` drift tests.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use archkeel_store::{
    probe_store, read_base_index, schema_python_module, write_base_store, write_code_store,
    ArtifactKind, BaseStoreInput, BaseTables, CodeStoreInput, CodeTables, ElementRow, GapRow,
    LayerKind, LocationRow, ProbeOutcome, RelationEvidenceRow, RelationRow, SnapshotMeta,
    SourceFileRow, StoreError, StoreIdentityCheck, StorePlan, SystemMapEdgeRow,
    VerificationSummaryRow, CURRENT_STORE_FORMAT,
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
                config_path: "archkeel.toml",
                system_mode: false,
            },
            tables: &BaseTables::default(),
        },
    )?;
    let code_tables = CodeTables::default();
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
                config_path: "archkeel.toml",
                system_mode: false,
            },
            tables: &code_tables,
        },
        || Ok(()),
    )?;
    Ok((base_path, code_path))
}

fn assert_code_tables_present(conn: &Connection) -> rusqlite::Result<()> {
    for table in [
        "code_file",
        "code_file_gap",
        "code_body",
        "code_element",
        "code_relation",
        "code_relation_evidence",
        "code_superseded_relation",
        "code_navigation",
    ] {
        let count: i64 = conn.query_row(
            "SELECT count(*) FROM code.sqlite_schema WHERE type = 'table' AND name = ?1",
            [table],
            |r| r.get(0),
        )?;
        assert_eq!(count, 1, "missing code table {table}");
    }
    Ok(())
}

fn seed_and_verify_union(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO code.code_element(id, name, kind, parent, is_test, body) VALUES ('e2', 'test_a', 'function', 'm2', 1, '{}')",
        [],
    )?;
    conn.execute(
        "INSERT INTO code.code_superseded_relation VALUES ('r1')",
        [],
    )?;
    conn.execute(
        "INSERT INTO code.code_relation(id, source, target, kind, resolution, evidence_count, body) VALUES ('r1', 'e1', 'e2', 'call', 'source_candidate', 1, '{}')",
        [],
    )?;
    conn.execute(
        "INSERT INTO code.code_relation_evidence(relation_id, seq, loc_id, role, part) VALUES ('r1', 0, 2, 'call', 'tests')",
        [],
    )?;

    let total_elements: i64 = conn.query_row(
        "SELECT count(*) FROM (SELECT id FROM main.element UNION ALL SELECT id FROM code.code_element)",
        [],
        |r| r.get(0),
    )?;
    assert_eq!(total_elements, 2);

    let upgraded_target: String = conn.query_row(
        "SELECT target FROM (\
           SELECT id, target FROM main.relation r \
           WHERE NOT EXISTS (SELECT 1 FROM code.code_superseded_relation s WHERE s.id = r.id) \
           UNION ALL \
           SELECT id, target FROM code.code_relation\
         ) WHERE id = 'r1'",
        [],
        |r| r.get(0),
    )?;
    assert_eq!(upgraded_target, "e2");
    Ok(())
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
        "INSERT INTO relation(id, source, target, kind, evidence_count, body) VALUES ('r1', 'e1', NULL, 'call', 1, '{}')",
        [],
    )
    .expect("insert base relation");
    conn.execute(
        "INSERT INTO relation_evidence(relation_id, seq, loc_id, role, part) VALUES ('r1', 0, 1, 'call', 'core')",
        [],
    )
    .expect("insert base relation_evidence");

    conn.execute(
        "ATTACH DATABASE ?1 AS code",
        [code_path.to_str().expect("utf8 path")],
    )
    .expect("attach code store");
    assert_code_tables_present(&conn).expect("verify code tables");
    seed_and_verify_union(&conn).expect("verify union across attached code store");
}

fn sample_base_tables() -> BaseTables {
    BaseTables {
        verification_summary: Some(VerificationSummaryRow {
            kind: "verification".to_owned(),
            mode: "system".to_owned(),
            status: "PASS".to_owned(),
            exit_code: 0,
            ..VerificationSummaryRow::default()
        }),
        gap: vec![GapRow {
            id: "gap:1".to_owned(),
            kind: "unresolved".to_owned(),
            rule: Some("R1".to_owned()),
            subject: "src/lib.rs".to_owned(),
            reason: "missing".to_owned(),
            at: Some("src/lib.rs:10".to_owned()),
            part: None,
            body_json: "{}".to_owned(),
        }],
        system_map_edge: vec![SystemMapEdgeRow {
            seq: 0,
            source: "component:a".to_owned(),
            target: Some("component:b".to_owned()),
            kind: archkeel_store::RelationKind::Import,
            resolution: archkeel_store::RelationResolution::Local,
            count: 3,
            aggregate: true,
            relation_id: String::new(),
            aggregate_id: "agg-1".to_owned(),
            origin: Some("module".to_owned()),
            source_name: Some("A".to_owned()),
            target_name: Some("B".to_owned()),
        }],
        source_file: vec![SourceFileRow {
            file_id: 1,
            path: "src/lib.rs".to_owned(),
            digest: Some("abc".to_owned()),
            status: Some("indexed".to_owned()),
            reason: None,
        }],
        location: vec![LocationRow {
            loc_id: 1,
            ref_id: "ref-1".to_owned(),
            file_id: 1,
            line: 10,
            end_line: Some(12),
            col: Some(4),
        }],
        element: vec![ElementRow {
            id: "module:a".to_owned(),
            name: "a".to_owned(),
            kind: "module".to_owned(),
            parent: "component:a".to_owned(),
            source_loc_id: Some(1),
            body: "{}".to_owned(),
            ..ElementRow::default()
        }],
        relation: vec![RelationRow {
            id: "relation:import:1".to_owned(),
            source: "module:a".to_owned(),
            target: Some("module:b".to_owned()),
            kind: archkeel_store::RelationKind::Import,
            loc_id: Some(1),
            count: Some(1),
            evidence_count: 1,
            source_name: Some("a".to_owned()),
            target_name: Some("b".to_owned()),
            body: "{}".to_owned(),
            part: None,
            resolution: None,
            fact_id: None,
            edge_id: None,
            origin_incomplete: false,
        }],
        relation_evidence: vec![RelationEvidenceRow {
            relation_id: "relation:import:1".to_owned(),
            seq: 0,
            loc_id: 1,
            role: Some("site".to_owned()),
            part: None,
            evidence_id: None,
        }],
        ..BaseTables::default()
    }
}

#[test]
fn write_base_store_persists_typed_rows_and_relational_locations() {
    let tmp = TempRoot::new("base-rows").expect("create temp root");
    let ev_key = "1".repeat(64);
    let dec_key = "2".repeat(64);
    let repo_hash = "3".repeat(64);
    let base_path = tmp
        .path()
        .join(&repo_hash)
        .join(format!("{dec_key}.sqlite3"));
    let plan = StorePlan {
        cache_root: tmp.path().to_path_buf(),
        repo_hash: repo_hash.clone(),
        final_path: base_path.clone(),
        max_cache_bytes: 64 * 1024 * 1024,
        max_generation_bytes: 32 * 1024 * 1024,
    };
    let mut tables = sample_base_tables();
    tables.relation[0].count = None;
    tables.relation.push(RelationRow {
        id: "resolved".to_owned(),
        resolution: Some(archkeel_store::RelationResolution::Resolved),
        ..tables.relation[0].clone()
    });
    write_base_store(
        &plan,
        BaseStoreInput {
            meta: SnapshotMeta {
                artifact_kind: ArtifactKind::Verification,
                evidence_key: &ev_key,
                decision_key: Some(&dec_key),
                code_key: None,
                compiler_evidence_key: Some("comp-1"),
                eval_build: Some("eval-1"),
                root: "/repo",
                contract_revision: Some("rev-1"),
                contract_digest: Some("cdig-1"),
                built_at_head: Some("0123456789abcdef"),
                built_dirty: Some(false),
                system_id: Some("sys"),
                system_name: Some("Sys"),
                limitations_recorded: true,
                config_path: "archkeel.toml",
                system_mode: false,
            },
            tables: &tables,
        },
    )
    .expect("write populated base store");

    let conn = Connection::open(&base_path).expect("open base store");
    assert_stored_graph(&conn).expect("read stored graph");

    let probed = probe_store(
        &plan,
        &StoreIdentityCheck {
            canonical_root: "/repo",
            layer: LayerKind::Base,
            evidence_key: &ev_key,
            secondary_key: &dec_key,
            eval_build: Some("eval-1"),
        },
    )
    .expect("probe populated base store");
    assert!(matches!(
        probed,
        ProbeOutcome::Hit {
            exit_code: Some(0),
            ..
        }
    ));

    let index = read_base_index(&plan).expect("read Base index");
    assert!(index.element_ids.contains("module:a"));
    assert!(index.relation_ids.contains("relation:import:1"));
    assert_eq!(index.resolved_targets_by_relation.len(), 1);
    assert_eq!(index.resolved_targets_by_relation["resolved"], "module:b");
    conn.execute("UPDATE relation SET resolution = 'unexpected'", [])
        .expect("simulate invalid store");
    assert!(matches!(
        read_base_index(&plan),
        Err(archkeel_store::StoreError::InvalidInput(_))
    ));
    assert_eq!(index.location_ids_by_ref.get("ref-1"), Some(&1));
    assert_eq!(index.max_file_id, 1);
}

fn assert_stored_graph(conn: &Connection) -> rusqlite::Result<()> {
    let is_test: Option<bool> = conn.query_row(
        "SELECT is_test FROM element WHERE id = 'module:a'",
        [],
        |row| row.get(0),
    )?;
    assert_eq!(is_test, None);
    let (status, target_name, path, edge_count): (String, String, String, i64) = conn.query_row(
        "SELECT vs.status, r.target_name, sf.path, sme.count \
             FROM verification_summary vs \
             JOIN relation r ON r.id = 'relation:import:1' \
             JOIN location l ON l.loc_id = r.loc_id \
             JOIN source_file sf ON sf.file_id = l.file_id \
             JOIN system_map_edge sme ON sme.seq = 0",
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    assert_eq!(status, "PASS");
    assert_eq!(target_name, "b");
    assert_eq!(path, "src/lib.rs");
    assert_eq!(edge_count, 3);
    let count: Option<i64> = conn.query_row(
        "SELECT count FROM relation WHERE id = 'relation:import:1'",
        [],
        |row| row.get(0),
    )?;
    assert_eq!(count, None);
    Ok(())
}

#[path = "schema/changed_inputs_tests.rs"]
mod changed_inputs_tests;
