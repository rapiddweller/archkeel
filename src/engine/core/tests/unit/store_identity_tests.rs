// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Counter-example and invariance tests for layered store keys (`evidence_key`, `code_key`, `decision_key`).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use archkeel_runner::Identity;
use archkeel_store::{
    probe_store, write_base_store, ArtifactKind, BaseStoreInput, BaseTables, LayerKind,
    ProbeOutcome, SnapshotMeta, StoreIdentityCheck, StorePlan,
};

use super::{compute, CheckIdentityRequest};
use crate::scan_contracts::preflight_single;

static SEQ: AtomicU64 = AtomicU64::new(1);

struct TempRepo(PathBuf);

impl TempRepo {
    fn new(label: &str) -> Self {
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "archkeel-core-ident-{label}-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(fs::canonicalize(&dir).unwrap())
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempRepo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn git_cmd(root: &Path, args: &[&str]) {
    let bin = if cfg!(windows) {
        "C:/Program Files/Git/cmd/git.exe"
    } else {
        "/usr/bin/git"
    };
    let status = Command::new(bin)
        .args(args)
        .current_dir(root)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?} failed");
}

fn git_head(root: &Path) -> String {
    let bin = if cfg!(windows) {
        "C:/Program Files/Git/cmd/git.exe"
    } else {
        "/usr/bin/git"
    };
    let out = Command::new(bin)
        .args(["rev-parse", "HEAD"])
        .current_dir(root)
        .output()
        .unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

fn commit(root: &Path, msg: &str) {
    git_cmd(root, &["add", "-A"]);
    git_cmd(
        root,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "-qm",
            msg,
        ],
    );
}

fn write_python_fixture(
    root: &Path,
    limit_max: u32,
    forbidden_target: &str,
    rationale: &str,
    limit_glob: &str,
) {
    fs::create_dir_all(root.join("pkg")).unwrap();
    fs::write(
        root.join("archkeel.toml"),
        "[scan]\nlanguage = \"python\"\nroots = [\"pkg\"]\nnamespace = \"pkg\"\n",
    )
    .unwrap();
    fs::write(root.join("pkg/__init__.py"), "").unwrap();
    fs::write(root.join("pkg/a.py"), "def alpha() -> int:\n    return 1\n").unwrap();
    fs::write(root.join("pkg/b.py"), "def beta() -> int:\n    return 2\n").unwrap();
    let contract = serde_json::json!({
        "schema": "archkeel-contract-6",
        "id": "pkg",
        "responsibilities": ["Own pkg."],
        "rules": [
            {
                "kind": "limit",
                "id": "FILE-LIMIT",
                "rationale": rationale,
                "provenance": ["archkeel.toml"],
                "decided_by": "agent",
                "metric": "physical_lines",
                "unit": "file",
                "max": limit_max,
                "source": { "include": [limit_glob] }
            },
            {
                "kind": "forbidden_dependency",
                "id": "NO-DEP",
                "rationale": rationale,
                "provenance": ["archkeel.toml"],
                "decided_by": "agent",
                "source": "pkg.a",
                "target": forbidden_target,
                "include_type_checking": true
            }
        ]
    });
    fs::write(
        root.join(".archkeel.json"),
        serde_json::to_string_pretty(&contract).unwrap(),
    )
    .unwrap();
}

fn ident_req(root: &Path, cache_root: Option<&Path>) -> CheckIdentityRequest {
    CheckIdentityRequest {
        root: root.to_str().unwrap().to_owned(),
        config: Some("archkeel.toml".to_owned()),
        config_optional: false,
        discover_root: false,
        system: false,
        discovery: false,
        rust_navigation: None,
        cache_root: cache_root.map(|p| p.to_str().unwrap().to_owned()),
        expected_evidence_key: None,
        expected_decision_key: None,
        expected_code_key: None,
        compare_snapshot: None,
        timings: false,
        include_verification: false,
    }
}

#[test]
fn condition_4_rule_only_edit_preserves_evidence_key_and_admitted_facts_bytes() {
    let repo = TempRepo::new("cond4");
    let r = repo.path();
    git_cmd(r, &["init", "-q"]);
    write_python_fixture(r, 500, "pkg.b", "Initial rule rationale.", "pkg/*.py");
    commit(r, "init");

    let before = compute(&ident_req(r, None)).unwrap();
    let id = Identity {
        root: r.to_str().unwrap(),
        config: "archkeel.toml",
        discover_root: false,
        git_head: None,
        dirty: None,
    };
    let prepared_before = preflight_single(&id, 64 << 20, false, false, None, None)
        .unwrap()
        .unwrap();
    let scanned_before = prepared_before.collector.collect(None, false).unwrap();
    let facts_before = serde_json::to_vec(scanned_before.reply.facts()).unwrap();

    // Edit ONLY rule predicates/thresholds/rationales (`limit.max`, `forbidden_dependency`, `rationale`).
    write_python_fixture(r, 750, "pkg.c", "Updated rule rationale.", "pkg/*.py");
    let after = compute(&ident_req(r, None)).unwrap();
    let prepared_after = preflight_single(&id, 64 << 20, false, false, None, None)
        .unwrap()
        .unwrap();
    let scanned_after = prepared_after.collector.collect(None, false).unwrap();
    let facts_after = serde_json::to_vec(scanned_after.reply.facts()).unwrap();

    assert_eq!(
        before.evidence_key, after.evidence_key,
        "rule-only edit changed evidence_key"
    );
    assert_eq!(
        before.code_key, after.code_key,
        "rule-only edit changed code_key"
    );
    assert_ne!(
        before.decision_key, after.decision_key,
        "rule-only edit must change decision_key"
    );

    // Clean -> dirty transition changes only `source.dirty`; all other Facts fields stay identical.
    let mut v_before: serde_json::Value = serde_json::from_slice(&facts_before).unwrap();
    let v_after: serde_json::Value = serde_json::from_slice(&facts_after).unwrap();
    assert_eq!(v_before["source"]["dirty"], false);
    assert_eq!(v_after["source"]["dirty"], true);
    v_before["source"]["dirty"] = serde_json::json!(true);
    assert_eq!(
        v_before, v_after,
        "rule-only edit changed Facts beyond source.dirty"
    );

    // Second rule-only edit (same `git_head` and `dirty = true`): raw serialized `Facts` bytes are byte-equal.
    write_python_fixture(r, 900, "pkg.d", "Third rule rationale.", "pkg/*.py");
    let after2 = compute(&ident_req(r, None)).unwrap();
    let prepared_after2 = preflight_single(&id, 64 << 20, false, false, None, None)
        .unwrap()
        .unwrap();
    let scanned_after2 = prepared_after2.collector.collect(None, false).unwrap();
    let facts_after2 = serde_json::to_vec(scanned_after2.reply.facts()).unwrap();
    assert_eq!(after.evidence_key, after2.evidence_key);
    assert_ne!(after.decision_key, after2.decision_key);
    assert_eq!(
        facts_after, facts_after2,
        "rule-only edit changed admitted Facts bytes"
    );

    // Counter-example: editing a collection-affecting glob (`limit.source.include`) MUST change evidence_key.
    write_python_fixture(r, 750, "pkg.c", "Updated rule rationale.", "pkg/a.py");
    let scope_changed = compute(&ident_req(r, None)).unwrap();
    assert_ne!(after.evidence_key, scope_changed.evidence_key);
    assert_ne!(after.decision_key, scope_changed.decision_key);
}

#[test]
fn condition_5_amended_commit_reuses_store_and_preserves_live_head_vs_built_at_head() {
    let repo = TempRepo::new("cond5");
    let cache = TempRepo::new("cond5-cache");
    let r = repo.path();
    git_cmd(r, &["init", "-q"]);
    write_python_fixture(r, 500, "pkg.b", "Rule.", "pkg/*.py");
    commit(r, "first commit");
    let head1 = git_head(r);

    let initial = compute(&ident_req(r, Some(cache.path()))).unwrap();
    assert_eq!(initial.git_head, head1);
    assert_eq!(initial.base_store.as_ref().unwrap().status, "missing");

    let base_path = cache
        .path()
        .join(&initial.repo_hash)
        .join(format!("{}.sqlite3", initial.decision_key));
    write_base_store(
        &StorePlan {
            cache_root: cache.path().to_path_buf(),
            repo_hash: initial.repo_hash.clone(),
            final_path: base_path.clone(),
            max_cache_bytes: 64 << 20,
            max_generation_bytes: 32 << 20,
        },
        BaseStoreInput {
            meta: SnapshotMeta {
                artifact_kind: ArtifactKind::Verification,
                evidence_key: &initial.evidence_key,
                decision_key: Some(&initial.decision_key),
                code_key: None,
                compiler_evidence_key: Some(&initial.compiler_evidence_key),
                eval_build: Some(&initial.eval_build),
                root: &initial.canonical_root,
                contract_revision: initial.contract_revision.as_deref(),
                contract_digest: None,
                built_at_head: Some(&head1),
                built_dirty: Some(false),
                system_id: None,
                system_name: None,
                limitations_recorded: true,
                config_path: "archkeel.toml",
                system_mode: false,
            },
            tables: &BaseTables::default(),
        },
    )
    .unwrap();

    // Amend commit message without touching any files -> new HEAD, identical keys, cache HIT.
    git_cmd(
        r,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "--amend",
            "--no-edit",
            "-m",
            "amended commit message",
        ],
    );
    let head2 = git_head(r);
    assert_ne!(head1, head2);

    let amended = compute(&ident_req(r, Some(cache.path()))).unwrap();
    assert_eq!(amended.evidence_key, initial.evidence_key);
    assert_eq!(amended.code_key, initial.code_key);
    assert_eq!(amended.decision_key, initial.decision_key);
    assert_eq!(
        amended.git_head, head2,
        "check-identity must return live HEAD"
    );
    let base_report = amended.base_store.unwrap();
    assert_eq!(base_report.status, "hit");
    assert_eq!(
        base_report.built_at_head.as_deref(),
        Some(head1.as_str()),
        "cached store built_at_head must remain strictly labelled as build-time provenance"
    );

    // Counter-example: probing the built store with a mismatched secondary key misses as Incompatible.
    let mismatch = probe_store(
        &StorePlan {
            cache_root: cache.path().to_path_buf(),
            repo_hash: amended.repo_hash,
            final_path: base_path,
            max_cache_bytes: 64 << 20,
            max_generation_bytes: 32 << 20,
        },
        &StoreIdentityCheck {
            canonical_root: &amended.canonical_root,
            layer: LayerKind::Base,
            evidence_key: &amended.evidence_key,
            secondary_key: "0000000000000000000000000000000000000000000000000000000000000000",
            eval_build: Some(&amended.eval_build),
        },
    )
    .unwrap();
    assert!(matches!(mismatch, ProbeOutcome::Incompatible { .. }));
}

#[test]
fn counter_examples_rust_navigation_discovery_mode_and_file_edits() {
    let repo = TempRepo::new("ce");
    let r = repo.path();
    git_cmd(r, &["init", "-q"]);
    write_python_fixture(r, 500, "pkg.b", "Rule.", "pkg/*.py");
    commit(r, "init");

    let base = compute(&ident_req(r, None)).unwrap();

    // Rust navigation has no inputs in this Python-only scope.
    let mut no_nav = ident_req(r, None);
    no_nav.rust_navigation = Some(false);
    let no_nav_res = compute(&no_nav).unwrap();
    assert_eq!(base.evidence_key, no_nav_res.evidence_key);
    assert_eq!(base.decision_key, no_nav_res.decision_key);
    assert_eq!(base.code_key, no_nav_res.code_key);

    // Switching verification -> discovery isolates keys.
    let mut disc = ident_req(r, None);
    disc.discovery = true;
    let disc_res = compute(&disc).unwrap();
    assert_ne!(base.evidence_key, disc_res.evidence_key);
    assert_ne!(base.decision_key, disc_res.decision_key);

    // Modifying a source file invalidates evidence_key, code_key, and decision_key.
    fs::write(r.join("pkg/a.py"), "def alpha() -> int:\n    return 42\n").unwrap();
    let mut check_expected = ident_req(r, None);
    check_expected.expected_evidence_key = Some(base.evidence_key.clone());
    check_expected.expected_decision_key = Some(base.decision_key.clone());
    check_expected.expected_code_key = Some(base.code_key.clone());
    let modified = compute(&check_expected).unwrap();
    assert_eq!(modified.matches_expected_evidence, Some(false));
    assert_eq!(modified.matches_expected_decision, Some(false));
    assert_eq!(modified.matches_expected_code, Some(false));
    assert!(modified.dirty);
}

#[test]
fn store_documents_belong_to_the_checked_contract_even_after_an_edit() {
    let repo = TempRepo::new("checked-documents");
    let root = repo.path();
    git_cmd(root, &["init", "-q"]);
    write_python_fixture(root, 500, "pkg.b", "Initial rule rationale.", "pkg/*.py");
    commit(root, "init");
    let request = ident_req(root, None);
    let checked = super::compute_with_inventory(&request).unwrap();
    write_python_fixture(root, 750, "pkg.b", "New limit.", "pkg/*.py");
    let meta = crate::store_publish_context::contract_enrichment(
        &checked.contract().unwrap().tree,
        &checked.inventory.canonical_root,
    );
    assert_eq!(meta.revision, checked.response.contract_revision);
    assert_eq!(
        meta.documents.unwrap()[".archkeel.json"]["rules"][0]["max"],
        500
    );
    let edited = super::compute_with_inventory(&request).unwrap();
    assert!(crate::store_publish_context::ensure_inventory_unchanged(&checked, &edited,).is_err());
}

#[test]
fn code_publication_refuses_a_source_edit_after_base_publication() -> Result<(), &'static str> {
    use crate::store_publish::{publish_base_from_request, StorePublishOutput};
    use crate::store_publish_context::INPUTS_CHANGED;
    use archkeel_runner::PhaseClock;

    let repo = TempRepo::new("edited-before-code");
    let cache = TempRepo::new("base-cache");
    let root = repo.path();
    git_cmd(root, &["init", "-q"]);
    write_python_fixture(root, 500, "pkg.b", "Check the package.", "pkg/*.py");
    commit(root, "init");

    // Keep Git dirty throughout so that only the inventory can expose the second edit.
    fs::write(root.join("pkg/a.py"), "def alpha() -> int:\n    return 2\n").unwrap();
    let clock = PhaseClock::monotonic();
    let mut request = serde_json::json!({
        "protocol": "archkeel-core-scan-2",
        "mode": "verification",
        "root": root,
        "config": "archkeel.toml"
    });
    let base = publish_base_from_request(
        &serde_json::to_vec(&request).unwrap(),
        Some(cache.path()),
        &clock,
    )
    .unwrap();
    let StorePublishOutput::Published(receipt) = base else {
        return Err("the initial Base must be available");
    };
    let pre = super::compute_with_inventory(&ident_req(root, Some(cache.path()))).unwrap();
    let id = &pre.response;
    let base = super::probe_base(
        cache.path(),
        &id.repo_hash,
        &id.canonical_root,
        &id.evidence_key,
        &id.decision_key,
        &id.eval_build,
        super::BaseUse::Content,
    )
    .unwrap();
    assert_eq!(base.path, Path::new(&receipt.store_path));

    // Keep the path and length. Only the source bytes differ from the published Base.
    fs::write(root.join("pkg/a.py"), "def alpha() -> int:\n    return 3\n").unwrap();
    request["code_index"] = serde_json::json!(true);
    let code =
        crate::scan::decode_store_scan_request(&serde_json::to_vec(&request).unwrap()).unwrap();
    let (exit, reason) = crate::store_publish_code::publish_code_layer(
        &code,
        ArtifactKind::Verification,
        cache.path(),
        &pre,
        &base.plan,
        &clock,
    )
    .unwrap_err();
    assert_eq!(exit, 2);
    assert!(reason.contains(INPUTS_CHANGED), "{reason}");
    let (_, stale_path) =
        super::make_code_plan(cache.path(), &id.repo_hash, &id.evidence_key, &id.code_key);
    assert!(!stale_path.exists());
    Ok(())
}

#[test]
fn format_code_store_error_gives_actionable_limit_messages() {
    let confirmed = crate::store_publish_code::format_code_store_error(
        archkeel_store::StoreError::SizeLimitExceeded("code", 1024 << 20, true),
    );
    assert!(confirmed.contains("1 GiB"), "{confirmed}");
    assert!(confirmed.contains("Definitions still work"), "{confirmed}");
    assert!(confirmed.contains("archkeel.toml"), "{confirmed}");
    assert!(
        !confirmed.contains("database or disk is full"),
        "{confirmed}"
    );

    let unconfirmed = crate::store_publish_code::format_code_store_error(
        archkeel_store::StoreError::SizeLimitExceeded("code", 1024 << 20, false),
    );
    assert!(unconfirmed.contains("1 GiB"), "{unconfirmed}");
    assert!(
        unconfirmed.contains("Definitions still work"),
        "{unconfirmed}"
    );
    assert!(unconfirmed.contains("archkeel.toml"), "{unconfirmed}");
    assert!(unconfirmed.contains("disk is full"), "{unconfirmed}");

    let other = crate::store_publish_code::format_code_store_error(
        archkeel_store::StoreError::InvalidInput("boom".to_owned()),
    );
    assert_eq!(other, "invalid store input: boom");
}

#[test]
fn discovery_verification_identity_matches_standalone_in_polyglot_repo() {
    let repo = TempRepo::new("polyglot-verif-id");
    let r = repo.path();
    git_cmd(r, &["init", "-q"]);
    write_python_fixture(r, 500, "pkg.b", "Polyglot check.", "pkg/*.py");
    fs::write(
        r.join("pyproject.toml"),
        "[project]\nname = \"pkg\"\nversion = \"0.1.0\"\nrequires-python = \">=3.11\"\n",
    )
    .unwrap();
    fs::create_dir_all(r.join("src")).unwrap();
    fs::write(
        r.join("Cargo.toml"),
        "[package]\nname = \"rust_side\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    fs::write(r.join("src/lib.rs"), "pub fn answer() -> u32 { 42 }\n").unwrap();
    commit(r, "polyglot init");

    let standalone = compute(&ident_req(r, None)).unwrap();
    let mut disc_req = ident_req(r, None);
    disc_req.discovery = true;
    disc_req.include_verification = true;
    let discovery = compute(&disc_req).unwrap();

    // Discovery sees both Rust and Python, while verification selects Python only.
    assert_ne!(discovery.evidence_key, standalone.evidence_key);
    let derived = discovery
        .verification_identity
        .expect("discovery with include_verification must derive single-project verification keys");
    assert_eq!(
        derived.evidence_key, standalone.evidence_key,
        "discovery Rust toolchain mutation must not pollute non-Rust verification evidence_key"
    );
    assert_eq!(derived.decision_key, standalone.decision_key);
    assert_eq!(derived.git_head, standalone.git_head);
}
