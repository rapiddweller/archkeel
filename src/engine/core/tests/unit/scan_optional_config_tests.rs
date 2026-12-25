// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Optional `archkeel.toml` tests: Discovery without TOML, single-part Verification from `.archkeel.json`
//! `scan` or deterministic project manifests, multi-part system verification without TOML, equivalent
//! run identity vs explicit TOML, and strict refusals for explicit missing/invalid config or ambiguity.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::tests::{fixture_repository, frame, repository, request};

#[test]
fn system_discovery_can_index_tests_that_verification_refuses() {
    let root = fixture_repository("system-test-scope", "U-two-parts");
    let config = root.join("alpha/src/a/archkeel.toml");
    let text = fs::read_to_string(&config).unwrap();
    fs::write(&config, format!("{text}\nexclude_test_sources = false\n")).unwrap();
    fs::write(
        root.join("alpha/src/a/test_api.py"),
        "def test_api(): pass\n",
    )
    .unwrap();
    let mut asked = request(&root);
    asked["system"] = json!(true);
    asked["config"] = json!("alpha/src/a/archkeel.toml");
    let refused = frame(&asked).0;
    assert_eq!(refused["outcome"], "refused", "{refused}");
    assert!(refused["reason"]
        .as_str()
        .unwrap()
        .contains("production code only"));
    asked["mode"] = json!("discovery");
    asked["code_index"] = json!(true);
    let observed = frame(&asked).0;
    assert_eq!(observed["outcome"], "completed", "{observed}");
    let symbols = observed["explorer"][0]["symbols"].as_array().unwrap();
    assert!(
        symbols.iter().any(|symbol| symbol["qualified_name"]
            .as_str()
            .is_some_and(|name| name.ends_with(".test_api.test_api"))),
        "{symbols:?}"
    );
}

struct TempRepo(PathBuf);

impl std::ops::Deref for TempRepo {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempRepo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn empty_repo(name: &str) -> TempRepo {
    let dir = std::env::temp_dir().join(format!(
        "archkeel-opt-toml-{name}-{}-{}",
        std::process::id(),
        archkeel_runner::steps()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    TempRepo(fs::canonicalize(&dir).unwrap())
}

fn commit_all(root: &Path) {
    let git = if cfg!(windows) {
        "C:/Program Files/Git/cmd/git.exe"
    } else {
        "/usr/bin/git"
    };
    for args in [
        &["init", "-q"][..],
        &["add", "-A"][..],
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "-qm",
            "init",
        ][..],
    ] {
        assert!(std::process::Command::new(git)
            .args(args)
            .current_dir(root)
            .status()
            .unwrap()
            .success());
    }
}

#[test]
fn discovery_succeeds_without_archkeel_toml_on_deterministic_project() {
    let root = repository("opt-discovery-no-toml");
    fs::remove_file(root.join("archkeel.toml")).unwrap();
    fs::remove_file(root.join(".archkeel.json")).unwrap();
    let mut asked = request(&root);
    asked["mode"] = json!("discovery");
    asked["explorer"] = json!(true);
    asked["config_optional"] = json!(true);
    asked.as_object_mut().unwrap().remove("git_head");
    asked.as_object_mut().unwrap().remove("dirty");

    let parses_before = archkeel_contract::testing::parse_count();
    let (frame, names_a_gap) = frame(&asked);
    assert!(!names_a_gap, "{frame}");
    assert_eq!(frame["mode"], "discovery");
    assert_eq!(frame["outcome"], "completed");
    assert!(frame["explorer"][0]["files"]
        .as_array()
        .is_some_and(|files| !files.is_empty()));
    assert_eq!(archkeel_contract::testing::parse_count(), parses_before);
}

#[test]
fn verification_from_contract_scan_without_toml_matches_explicit_toml() {
    let root = repository("opt-verify-contract-scan");
    let contract_path = root.join(".archkeel.json");
    let mut contract: Value = serde_json::from_slice(&fs::read(&contract_path).unwrap()).unwrap();
    contract.as_object_mut().unwrap().remove("declarations");
    contract["scan"] = json!({
        "language": "typescript",
        "roots": ["src"],
        "namespace": "shop",
        "tsconfig": "tsconfig.json"
    });
    fs::write(&contract_path, contract.to_string()).unwrap();

    // Run 1: with explicit `archkeel.toml` matching the same defaults.
    let mut with_toml = request(&root);
    with_toml.as_object_mut().unwrap().remove("git_head");
    with_toml.as_object_mut().unwrap().remove("dirty");
    let (explicit_frame, _) = frame(&with_toml);

    // Run 2: remove `archkeel.toml` and run with `config_optional: true`.
    fs::remove_file(root.join("archkeel.toml")).unwrap();
    let mut without_toml = request(&root);
    without_toml["config_optional"] = json!(true);
    without_toml.as_object_mut().unwrap().remove("git_head");
    without_toml.as_object_mut().unwrap().remove("dirty");
    let (optional_frame, _) = frame(&without_toml);

    assert_eq!(optional_frame["status"], explicit_frame["status"]);
    assert_eq!(optional_frame["rules"], explicit_frame["rules"]);
    // Reproducible run identity (`self_test.collect.request`) matches identically.
    assert_eq!(
        optional_frame["self_test"]["collect"]["request"],
        explicit_frame["self_test"]["collect"]["request"]
    );
}

#[test]
fn verification_succeeds_without_archkeel_toml_from_deterministic_manifest() {
    let root = repository("opt-verify-manifest");
    let contract_path = root.join(".archkeel.json");
    let mut contract: Value = serde_json::from_slice(&fs::read(&contract_path).unwrap()).unwrap();
    contract.as_object_mut().unwrap().remove("declarations");
    contract.as_object_mut().unwrap().remove("scan");
    // Write a package.json matching namespace `demo` so deterministic detection matches the contract.
    fs::write(root.join("package.json"), r#"{"name": "demo"}"#).unwrap();
    fs::write(root.join("shared.ts"), "export const shared = 1;").unwrap();
    fs::write(
        root.join("tsconfig.json"),
        r#"{"include":["src","shared.ts"]}"#,
    )
    .unwrap();
    fs::write(&contract_path, contract.to_string()).unwrap();
    fs::remove_file(root.join("archkeel.toml")).unwrap();

    let mut asked = request(&root);
    asked["config_optional"] = json!(true);
    asked.as_object_mut().unwrap().remove("git_head");
    asked.as_object_mut().unwrap().remove("dirty");
    let (result, _) = frame(&asked);
    assert_eq!(result["outcome"], "completed", "{result}");
    assert_eq!(
        result["self_test"]["collect"]["request"]["scope"]["namespace"],
        "demo"
    );
    assert_eq!(
        result["self_test"]["collect"]["request"]["scope"]["roots"],
        json!(["."])
    );
    let files = result["coverage"][0]["selected_files"].as_array().unwrap();
    assert!(files.iter().any(|file| file == "shared.ts"), "{files:?}");
}

#[test]
fn multi_part_system_verifies_without_any_archkeel_toml() {
    let root = empty_repo("multipart-no-toml");
    fs::create_dir_all(root.join("docs")).unwrap();
    fs::write(root.join("docs/target.md"), "# Target\n").unwrap();
    fs::write(
        root.join(".archkeel.json"),
        json!({
            "schema": "archkeel-contract-6",
            "id": "shop",
            "responsibilities": ["Hold the two services."],
            "rules": [
                {"id": "REQUIRES", "kind": "complete_requires", "rationale": "Keep boundaries.", "provenance": ["docs/target.md"], "decided_by": "architect"},
                {"id": "CYCLES", "kind": "no_component_cycles", "rationale": "No cycles.", "provenance": ["docs/target.md"], "decided_by": "architect"}
            ]
        })
        .to_string(),
    )
    .unwrap();

    // Part 1: alpha Python service with pyproject.toml and NO archkeel.toml.
    fs::create_dir_all(root.join("alpha/a")).unwrap();
    fs::write(
        root.join("alpha/.archkeel.json"),
        json!({
            "schema": "archkeel-contract-6",
            "id": "alpha",
            "responsibilities": ["Own alpha."],
            "modules": ["a.x"]
        })
        .to_string(),
    )
    .unwrap();
    fs::write(
        root.join("alpha/pyproject.toml"),
        "[project]\nname = \"a\"\n",
    )
    .unwrap();
    fs::write(root.join("alpha/a/__init__.py"), "").unwrap();
    fs::write(root.join("alpha/a/x.py"), "def run():\n    return 1\n").unwrap();

    // Part 2: beta Python service with pyproject.toml and NO archkeel.toml.
    fs::create_dir_all(root.join("beta/b")).unwrap();
    fs::write(
        root.join("beta/.archkeel.json"),
        json!({
            "schema": "archkeel-contract-6",
            "id": "beta",
            "responsibilities": ["Own beta."],
            "requires": [{"component": "alpha", "rationale": "Call alpha.", "through": [], "modules": ["a.x"]}]
        })
        .to_string(),
    )
    .unwrap();
    fs::write(
        root.join("beta/pyproject.toml"),
        "[project]\nname = \"b\"\n",
    )
    .unwrap();
    fs::write(root.join("beta/b/__init__.py"), "").unwrap();
    fs::write(
        root.join("beta/b/y.py"),
        "import a.x\n\ndef go():\n    return a.x.run()\n",
    )
    .unwrap();

    commit_all(&root);

    let asked = json!({
        "protocol": "archkeel-core-scan-2",
        "mode": "verification",
        "root": root.to_str().unwrap(),
        "config_optional": true,
        "system": true
    });
    let (result, _) = frame(&asked);
    assert_eq!(result["status"], "PASS", "{result}");
    let parts: Vec<&str> = result["coverage"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["part"].as_str().unwrap())
        .collect();
    assert_eq!(parts, ["alpha", "beta"]);
}

#[test]
fn explicit_missing_or_invalid_config_and_ambiguous_projects_are_refused() {
    let root = repository("opt-strict-refusals");

    // 1. Explicitly requested missing config MUST be refused (never fall back to defaults).
    let mut missing = request(&root);
    missing["config"] = json!("missing.toml");
    missing["config_optional"] = json!(false);
    let (refused_missing, names_gap) = frame(&missing);
    assert!(names_gap);
    assert_eq!(refused_missing["outcome"], "refused", "{refused_missing}");
    assert!(refused_missing["reason"]
        .as_str()
        .unwrap()
        .contains("cannot read missing.toml"));

    // 2. Invalid TOML in `archkeel.toml` MUST be refused even when `config_optional` is true.
    fs::write(root.join("archkeel.toml"), "[scan\nbroken = [").unwrap();
    let mut invalid = request(&root);
    invalid["config_optional"] = json!(true);
    invalid.as_object_mut().unwrap().remove("git_head");
    invalid.as_object_mut().unwrap().remove("dirty");
    let (refused_invalid, names_gap) = frame(&invalid);
    assert!(names_gap);
    assert_eq!(refused_invalid["outcome"], "refused", "{refused_invalid}");
    assert!(refused_invalid["reason"]
        .as_str()
        .unwrap()
        .contains("invalid archkeel.toml"));

    // 3. Ambiguous multi-language root (both Cargo.toml and tsconfig.json) without archkeel.toml
    // or contract `scan` MUST be refused and never guessed.
    fs::remove_file(root.join("archkeel.toml")).unwrap();
    fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    let mut ambiguous = request(&root);
    ambiguous["config_optional"] = json!(true);
    ambiguous.as_object_mut().unwrap().remove("git_head");
    ambiguous.as_object_mut().unwrap().remove("dirty");
    let (refused_ambiguous, names_gap) = frame(&ambiguous);
    assert!(names_gap);
    assert_eq!(
        refused_ambiguous["outcome"], "refused",
        "{refused_ambiguous}"
    );
    assert!(refused_ambiguous["reason"]
        .as_str()
        .unwrap()
        .contains("ambiguous project layout"));
    assert_eq!(refused_ambiguous["refusal_kind"], "no_single_project");
}

#[test]
fn child_components_with_declared_scan_verify_in_system_without_toml() {
    let root = empty_repo("child-scan-no-toml");
    fs::create_dir_all(root.join("docs")).unwrap();
    fs::write(root.join("docs/target.md"), "# Target\n").unwrap();
    fs::write(
        root.join(".archkeel.json"),
        json!({
            "schema": "archkeel-contract-6",
            "id": "shop",
            "responsibilities": ["Hold the two services."],
            "rules": [
                {"id": "REQUIRES", "kind": "complete_requires", "rationale": "Keep boundaries.", "provenance": ["docs/target.md"], "decided_by": "architect"},
                {"id": "CYCLES", "kind": "no_component_cycles", "rationale": "No cycles.", "provenance": ["docs/target.md"], "decided_by": "architect"}
            ]
        })
        .to_string(),
    )
    .unwrap();

    // No `archkeel.toml` and no `pyproject.toml` anywhere: child `scan` owns measurement scope.
    fs::create_dir_all(root.join("alpha/src/a")).unwrap();
    fs::write(
        root.join("alpha/.archkeel.json"),
        json!({
            "schema": "archkeel-contract-6",
            "id": "alpha",
            "responsibilities": ["Own alpha."],
            "modules": ["a.x"],
            "scan": {
                "language": "python",
                "roots": ["alpha/src"],
                "namespace": "a"
            }
        })
        .to_string(),
    )
    .unwrap();
    fs::write(root.join("alpha/src/a/__init__.py"), "").unwrap();
    fs::write(root.join("alpha/src/a/x.py"), "def run():\n    return 1\n").unwrap();

    fs::create_dir_all(root.join("beta/src/b")).unwrap();
    fs::write(
        root.join("beta/.archkeel.json"),
        json!({
            "schema": "archkeel-contract-6",
            "id": "beta",
            "responsibilities": ["Own beta."],
            "requires": [{"component": "alpha", "rationale": "Call alpha.", "through": [], "modules": ["a.x"]}],
            "scan": {
                "language": "python",
                "roots": ["beta/src"],
                "namespace": "b"
            }
        })
        .to_string(),
    )
    .unwrap();
    fs::write(root.join("beta/src/b/__init__.py"), "").unwrap();
    fs::write(
        root.join("beta/src/b/y.py"),
        "import a.x\n\ndef go():\n    return a.x.run()\n",
    )
    .unwrap();

    commit_all(&root);

    let asked = json!({
        "protocol": "archkeel-core-scan-2",
        "mode": "verification",
        "root": root.to_str().unwrap(),
        "config_optional": true,
        "system": true
    });
    let (result, _) = frame(&asked);
    assert_eq!(result["status"], "PASS", "{result}");
    let parts: Vec<&str> = result["coverage"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["part"].as_str().unwrap())
        .collect();
    assert_eq!(parts, ["alpha", "beta"]);
}

#[test]
fn dart_pubspec_with_inline_comment_and_quoted_name_parses_via_saphyr() {
    for (label, pubspec, expected_ns) in [
        (
            "inline-comment",
            "name: my_app # inline comment\nenvironment:\n  sdk: ^3.4.0\n",
            "my_app",
        ),
        (
            "quoted",
            "name: \"quoted_app\"\nenvironment:\n  sdk: ^3.4.0\n",
            "quoted_app",
        ),
    ] {
        let root = empty_repo(&format!("dart-pubspec-{label}"));
        fs::create_dir_all(root.join("lib")).unwrap();
        fs::write(root.join("pubspec.yaml"), pubspec).unwrap();
        fs::write(root.join("lib/main.dart"), "int run() => 1;\n").unwrap();
        commit_all(&root);

        let asked = json!({
            "protocol": "archkeel-core-scan-2",
            "mode": "discovery",
            "root": root.to_str().unwrap(),
            "config_optional": true,
            "explorer": true
        });
        let (result, names_gap) = frame(&asked);
        assert!(!names_gap, "{label}: {result}");
        assert_eq!(result["outcome"], "completed", "{label}: {result}");
        assert_eq!(
            result["explorer"][0]["language"], "dart",
            "{label}: {result}"
        );
        assert_eq!(
            result["explorer"][0]["files"][0]["module"],
            format!("{expected_ns}.main"),
            "{label}: {result}"
        );
        assert_eq!(
            result["coverage"][0]["roots"],
            json!(["lib/**"]),
            "{label}: {result}"
        );
    }
}
