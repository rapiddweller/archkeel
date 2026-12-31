// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Typed Code-layer SQLite store write, probe, and torn-write precheck tests.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use archkeel_store::{
    probe_store, write_base_store, write_code_store, ArtifactKind, BaseStoreInput, BaseTables,
    CodeBodyRow, CodeCoverageRow, CodeFileGapRow, CodeFileRow, CodeStoreInput, CodeTables,
    ElementRow, LayerKind, LocationRow, ProbeOutcome, RelationEvidenceRow, RelationRow,
    SnapshotMeta, SourceFileRow, StoreError, StoreIdentityCheck, StorePlan, BUILDING_PREFIX,
};
use rusqlite::Connection;

static TEST_SEQ: AtomicU64 = AtomicU64::new(1);

struct TempRoot(PathBuf);

impl TempRoot {
    fn new(prefix: &str) -> std::io::Result<Self> {
        let id = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "archkeel-store-code-{prefix}-{}-{id}",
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

fn sample_code_call() -> RelationRow {
    RelationRow {
        id: "relation:call:prod".to_owned(),
        source: "definition:prod".to_owned(),
        target: Some("definition:callee".to_owned()),
        kind: archkeel_store::RelationKind::Call,
        resolution: Some(archkeel_store::RelationResolution::SourceCandidate),
        loc_id: Some(2),
        count: Some(1),
        evidence_count: 1,
        body: "{}".to_owned(),
        part: None,
        fact_id: None,
        edge_id: None,
        origin_incomplete: false,
        source_name: None,
        target_name: None,
    }
}

fn sample_code_tables() -> CodeTables {
    CodeTables {
        source_file: vec![SourceFileRow {
            file_id: 2,
            path: "tests/test_a.py".to_owned(),
            digest: Some("def".to_owned()),
            status: Some("indexed".to_owned()),
            reason: None,
        }],
        location: vec![LocationRow {
            loc_id: 2,
            ref_id: "ref-test-1".to_owned(),
            file_id: 2,
            line: 5,
            end_line: Some(8),
            col: Some(1),
        }],
        code_file: vec![CodeFileRow {
            path: "tests/test_a.py".to_owned(),
            part: None,
            language: Some("python".to_owned()),
            digest: Some("def".to_owned()),
            status: "indexed".to_owned(),
            reason: None,
            source_state: Some("complete".to_owned()),
            source_calls_state: Some("complete".to_owned()),
            definitions: Some(1),
            tests: Some(1),
            imports: Some(0),
            calls: Some(1),
            unlinked_calls: Some(0),
        }],
        code_file_gap: vec![CodeFileGapRow {
            seq: 0,
            path: Some("tests/test_a.py".to_owned()),
            part: None,
            kind: "source_resolution_gap".to_owned(),
            reason: "dynamic import".to_owned(),
            line: Some(5),
            end_line: Some(5),
            col: Some(1),
            evidence_id: Some("ev-gap".to_owned()),
            body: Some("{}".to_owned()),
        }],
        code_body: vec![CodeBodyRow {
            id: "definition:test_fn".to_owned(),
            digest: "b".repeat(64),
        }],
        code_element: vec![ElementRow {
            id: "definition:test_fn".to_owned(),
            name: "test_a.test_fn".to_owned(),
            kind: "function".to_owned(),
            parent: "module:tests.test_a".to_owned(),
            source_loc_id: Some(2),
            is_test: Some(true),
            body: "{}".to_owned(),
            ..ElementRow::default()
        }],
        code_relation: vec![sample_code_call()],
        code_relation_evidence: vec![RelationEvidenceRow {
            relation_id: "relation:call:prod".to_owned(),
            seq: 0,
            loc_id: 2,
            role: Some("call_site".to_owned()),
            part: None,
            evidence_id: None,
        }],
        code_superseded_relation: vec!["relation:call:prod".to_owned()],
        code_coverage: Some(CodeCoverageRow {
            test_definitions: 1,
            unlinked_calls: 0,
            source_candidates: 1,
            statically_resolved_calls: 2,
            call_coverage_partial: false,
            call_coverage_limitations_json: None,
        }),
    }
}

#[test]
fn write_code_store_persists_all_typed_delta_tables_and_probes_cleanly() {
    let tmp = TempRoot::new("code-rows").expect("create temp root");
    let ev_key = "1".repeat(64);
    let code_key = "4".repeat(64);
    let repo_hash = "3".repeat(64);
    let code_path = tmp
        .path()
        .join(&repo_hash)
        .join(format!("{ev_key}--code-{code_key}.sqlite3"));
    let plan = StorePlan {
        cache_root: tmp.path().to_path_buf(),
        repo_hash: repo_hash.clone(),
        final_path: code_path.clone(),
        max_cache_bytes: 64 * 1024 * 1024,
        max_generation_bytes: 32 * 1024 * 1024,
    };
    let tables = sample_code_tables();

    write_code_store(
        &plan,
        CodeStoreInput {
            meta: SnapshotMeta {
                artifact_kind: ArtifactKind::Verification,
                evidence_key: &ev_key,
                decision_key: None,
                code_key: Some(&code_key),
                compiler_evidence_key: None,
                eval_build: None,
                root: "/repo",
                contract_revision: None,
                contract_digest: None,
                built_at_head: Some("0123456789abcdef"),
                built_dirty: Some(false),
                system_id: None,
                system_name: None,
                limitations_recorded: true,
                config_path: "archkeel.toml",
                system_mode: false,
            },
            tables: &tables,
        },
        || Ok(()),
    )
    .expect("write code store");

    let conn = Connection::open(&code_path).expect("open code store");
    let (test_defs, candidates, superseded_cnt, body_digest): (i64, i64, i64, String) = conn
        .query_row(
            "SELECT cc.test_definitions, cc.source_candidates, \
             (SELECT count(*) FROM code_superseded_relation), cb.digest \
             FROM code_coverage cc \
             JOIN code_body cb ON cb.id = 'definition:test_fn'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .expect("query populated code tables");
    assert_eq!(test_defs, 1);
    assert_eq!(candidates, 1);
    let linked: i64 = conn
        .query_row(
            "SELECT statically_resolved_calls FROM code_coverage",
            [],
            |r| r.get(0),
        )
        .expect("navigation count");
    assert_eq!(linked, 2);
    assert_eq!(superseded_cnt, 1);
    assert_eq!(body_digest, "b".repeat(64));

    let probed = probe_store(
        &plan,
        &StoreIdentityCheck {
            canonical_root: "/repo",
            layer: LayerKind::Code,
            evidence_key: &ev_key,
            secondary_key: &code_key,
            eval_build: None,
        },
    )
    .expect("probe code store");
    assert!(matches!(
        probed,
        ProbeOutcome::Hit {
            exit_code: None,
            ..
        }
    ));
}

#[test]
fn write_code_store_precheck_failure_aborts_publication_and_leaves_no_building_files() {
    let tmp = TempRoot::new("code-precheck").expect("create temp dir");
    let repo_hash = "5".repeat(64);
    let ev = "6".repeat(64);
    let code = "7".repeat(64);
    let plan = StorePlan {
        cache_root: tmp.path().to_path_buf(),
        repo_hash: repo_hash.clone(),
        final_path: tmp
            .path()
            .join(&repo_hash)
            .join(format!("{ev}--code-{code}.sqlite3")),
        max_cache_bytes: 16 << 20,
        max_generation_bytes: 16 << 20,
    };
    let tables = CodeTables::default();
    let err = write_code_store(
        &plan,
        CodeStoreInput {
            meta: SnapshotMeta {
                artifact_kind: ArtifactKind::Verification,
                evidence_key: &ev,
                decision_key: None,
                code_key: Some(&code),
                compiler_evidence_key: None,
                eval_build: None,
                root: "/repo",
                contract_revision: None,
                contract_digest: None,
                built_at_head: Some("0123456789abcdef"),
                built_dirty: Some(false),
                system_id: None,
                system_name: None,
                limitations_recorded: true,
                config_path: "archkeel.toml",
                system_mode: false,
            },
            tables: &tables,
        },
        || {
            Err(StoreError::InvalidInput(
                "source changed mid-scan".to_owned(),
            ))
        },
    )
    .expect_err("failed precheck must abort code store publication");
    assert!(matches!(err, StoreError::InvalidInput(_)));
    assert!(!plan.final_path.exists());
    let leftover: Vec<_> = fs::read_dir(plan.final_path.parent().expect("repo dir"))
        .expect("read repo dir")
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(BUILDING_PREFIX))
        .collect();
    assert!(
        leftover.is_empty(),
        "aborted precheck must remove temporary building file: {leftover:?}"
    );
}

#[test]
fn probe_never_serves_a_base_store_as_a_code_index() {
    // A Base reply carries no written calls, so the layer alone must refuse it, even when the keys match.
    let tmp = TempRoot::new("code-layer").expect("create temp dir");
    let repo_hash = "8".repeat(64);
    let key = "9".repeat(64);
    let plan = StorePlan {
        cache_root: tmp.path().to_path_buf(),
        repo_hash: repo_hash.clone(),
        final_path: tmp.path().join(&repo_hash).join(format!("{key}.sqlite3")),
        max_cache_bytes: 16 << 20,
        max_generation_bytes: 16 << 20,
    };
    let meta = SnapshotMeta {
        artifact_kind: ArtifactKind::Verification,
        evidence_key: &key,
        decision_key: Some(&key),
        code_key: Some(&key),
        compiler_evidence_key: None,
        eval_build: None,
        root: "/repo",
        contract_revision: None,
        contract_digest: None,
        built_at_head: Some("0123456789abcdef"),
        built_dirty: Some(false),
        system_id: None,
        system_name: None,
        limitations_recorded: true,
        config_path: "archkeel.toml",
        system_mode: false,
    };
    let tables = BaseTables::default();
    write_base_store(
        &plan,
        BaseStoreInput {
            meta,
            tables: &tables,
        },
    )
    .expect("write base store");
    let check = StoreIdentityCheck {
        canonical_root: "/repo",
        layer: LayerKind::Code,
        evidence_key: &key,
        secondary_key: &key,
        eval_build: None,
    };
    assert!(matches!(
        probe_store(&plan, &check).expect("probe as code"),
        ProbeOutcome::Incompatible { .. }
    ));
}

#[test]
fn write_code_store_reports_size_limit_when_rows_exceed_max_generation_bytes() {
    let tmp = TempRoot::new("code-limit").expect("create temp dir");
    let repo_hash = "c".repeat(64);
    let ev = "d".repeat(64);
    let code = "e".repeat(64);
    let limit = 512 * 1024;
    let plan = StorePlan {
        cache_root: tmp.path().to_path_buf(),
        repo_hash: repo_hash.clone(),
        final_path: tmp
            .path()
            .join(&repo_hash)
            .join(format!("{ev}--code-{code}.sqlite3")),
        max_cache_bytes: 16 << 20,
        max_generation_bytes: limit,
    };
    let meta = SnapshotMeta {
        artifact_kind: ArtifactKind::Discovery,
        evidence_key: &ev,
        decision_key: None,
        code_key: Some(&code),
        compiler_evidence_key: None,
        eval_build: None,
        root: "/repo",
        contract_revision: None,
        contract_digest: None,
        built_at_head: None,
        built_dirty: None,
        system_id: None,
        system_name: None,
        limitations_recorded: true,
        config_path: "archkeel.toml",
        system_mode: false,
    };

    // Small payload below the same limit succeeds unchanged.
    write_code_store(
        &plan,
        CodeStoreInput {
            meta,
            tables: &CodeTables::default(),
        },
        || Ok(()),
    )
    .expect("empty code store must fit within 512 KiB");

    // Large payload exceeding max_generation_bytes fails with SizeLimitExceeded, not raw SQLITE_FULL.
    let mut big = CodeTables::default();
    let payload = "x".repeat(4000);
    for seq in 0..200_i64 {
        big.code_file_gap.push(CodeFileGapRow {
            seq,
            path: Some("pkg/a.java".to_owned()),
            part: None,
            kind: "unlinked".to_owned(),
            reason: "unresolved".to_owned(),
            line: Some(seq),
            end_line: Some(seq),
            col: None,
            evidence_id: None,
            body: Some(payload.clone()),
        });
    }
    let err = write_code_store(&plan, CodeStoreInput { meta, tables: &big }, || Ok(()))
        .expect_err("oversized code store must fail against max_generation_bytes");
    assert!(
        matches!(
            err,
            StoreError::SizeLimitExceeded(LayerKind::Code, limit_bytes, _) if limit_bytes == limit
        ),
        "unexpected error: {err:?}"
    );
    let msg = err.to_string();
    assert!(msg.contains("512 KiB"), "{msg}");
    assert!(!msg.contains("database or disk is full"), "{msg}");
}
