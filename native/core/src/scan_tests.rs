// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// The scan request (AD-406): it takes only the scan identity, the core runs the collector, and a
// refused scan or a forged field never decides a run.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::json;

use super::*;

fn answer(input: &[u8]) -> Result<Answered, crate::refusal::Error> {
    crate::scan_answer(input)
}

#[path = "scan_explorer_tests.rs"]
mod explorer_tests;

#[path = "scan_hostile_tests.rs"]
mod hostile_review;

#[path = "scan_attribute_tests.rs"]
mod attribute_review;

#[path = "scan_timings_tests.rs"]
mod timings_review;

#[path = "scan_trust_tests.rs"]
mod trust_tests;

#[test]
fn missing_provenance_is_derived_and_a_false_clean_claim_is_refused() {
    let root = repository("provenance");
    import_only(&root);
    let mut request = request(&root);
    request.as_object_mut().unwrap().remove("git_head");
    request.as_object_mut().unwrap().remove("dirty");
    let (clean, _) = frame(&request);
    assert_eq!(
        clean["self_test"]["collect"]["request"]["snapshot"]["dirty"],
        false
    );
    fs::write(root.join("untracked.txt"), "new file").unwrap();
    let (dirty, _) = frame(&request);
    assert_eq!(
        dirty["self_test"]["collect"]["request"]["snapshot"]["dirty"],
        true
    );
    request["dirty"] = json!(false);
    let (refused, names) = frame(&request);
    assert!(names);
    assert_eq!(refused["mode"], "verification");
    assert_eq!(refused["outcome"], "refused");
    assert!(refused.get("status").is_none());
    assert!(refused["reason"].as_str().unwrap().contains("dirty"));
    assert!(refused.get("contract_digest").is_none());
}

/// Keep the TypeScript fixture within the import-level profile.
fn import_only(root: &Path) {
    let path = root.join("architecture-contract.json");
    let mut contract: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    contract.as_object_mut().unwrap().remove("declarations");
    fs::write(path, contract.to_string()).unwrap();
    assert!(git_at(root)
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "-qam",
            "Import-level contract"
        ])
        .status()
        .unwrap()
        .success());
}

fn git_at(root: &Path) -> std::process::Command {
    let git = if cfg!(windows) {
        "C:/Program Files/Git/cmd/git.exe"
    } else {
        "/usr/bin/git"
    };
    let mut command = std::process::Command::new(git);
    command.current_dir(root);
    command
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// A copy of the H-typescript fixture with a Git directory, canonical.
pub(crate) struct Scratch(PathBuf);

impl std::ops::Deref for Scratch {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl AsRef<Path> for Scratch {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub(crate) fn repository(name: &str) -> Scratch {
    fixture_repository(name, "H-typescript")
}

pub(super) fn fixture_repository(name: &str, fixture: &str) -> Scratch {
    let root = Scratch(
        fs::canonicalize(std::env::temp_dir())
            .unwrap()
            .join(format!("archkeel-core-scan-{name}-{}", std::process::id())),
    );
    let _ = fs::remove_dir_all(&root);
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(fixture);
    copy(&fixture, &root);
    for args in [
        vec!["init", "-q"],
        vec!["add", "."],
        vec![
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "-qm",
            "fixture",
        ],
    ] {
        assert!(git_at(&root).args(args).status().unwrap().success());
    }
    root
}

#[test]
fn published_windows_keep_the_model_assignment_and_eval_approval() {
    let root = fixture_repository("publication-window", "Q-approved-window");
    let request = request(&root);
    let (approved, _) = frame(&request);
    let inventory = &approved["windows"]["WINDOWS-ACCEPTED"][0];
    assert_eq!(approved["rules"]["WINDOWS-ACCEPTED"][1], "CONDITIONAL_PASS");
    assert_eq!(inventory["component"]["kind"], "assigned");
    assert_eq!(inventory["component"]["component_id"], "COMP-SERVICE");
    assert_eq!(inventory["approval"]["pattern_id"], "REVIEW-WRITER");
    assert!(inventory["approval"]["premise_id"].is_string());
    let origin = &inventory["origin"];
    assert_eq!(origin["kind"], "gap");
    assert!(approved["collection_gaps"]
        .as_array()
        .unwrap()
        .iter()
        .any(|gap| gap["id"] == origin["id"]));

    let path = root.join("architecture-contract.json");
    let mut contract: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    contract["declarations"]["window_patterns"][0]["entry_digest"] = json!("0".repeat(64));
    fs::write(&path, contract.to_string()).unwrap();
    let (rejected, _) = frame(&request);
    let inventory = &rejected["windows"]["WINDOWS-ACCEPTED"][0];
    let finding = &rejected["details"]["WINDOWS-ACCEPTED"][0];
    assert_eq!(rejected["rules"]["WINDOWS-ACCEPTED"][1], "FAIL");
    assert_eq!(finding["window_id"], inventory["id"]);
    assert_eq!(finding["source_component"], "COMP-SERVICE");
    assert_eq!(
        finding["source_component"],
        inventory["component"]["component_id"]
    );
    assert!(finding["target_component"].is_null());
    assert!(inventory.get("approval").is_none());
    assert_eq!(
        inventory["rejected_approvals"][0],
        json!({"approval_id": "REVIEW-WRITER", "reason": "digest_changed"})
    );
}

pub(crate) fn request(root: &Path) -> serde_json::Value {
    json!({
        "protocol": "archkeel-core-scan-2",
        "mode": "verification",
        "root": root.to_str().unwrap(),
        "config": "archkeel.toml",
    })
}

fn frame(request: &serde_json::Value) -> (Value, bool) {
    let answered = answer(request.to_string().as_bytes()).unwrap();
    (Value::Object(answered.frame), answered.names_a_gap)
}

#[test]
fn the_core_runs_the_collector_and_derives_the_request() {
    let root = repository("decide");
    import_only(&root);
    let before = archkeel_eval::rule_execution_count();
    let (frame, _) = frame(&request(&root));
    assert_eq!(frame["mode"], "verification");
    assert_eq!(frame["outcome"], "completed");
    assert!(frame["contract_digest"].is_string());
    assert!(frame["status"].is_string());
    let rules = frame["self_test"]["contract"]["rules"].as_object().unwrap();
    assert_eq!(archkeel_eval::rule_execution_count() - before, rules.len());
    let derived = derived(&frame).unwrap();
    assert_eq!(derived["protocol_version"], "8.0.0");
    assert_eq!(derived["snapshot"]["root"], root.to_str().unwrap());
    assert_eq!(
        derived["scope"],
        json!({"roots": ["src"], "namespace": "shop"})
    );
    assert_eq!(
        derived["resolver"],
        json!({"language": "typescript", "tsconfig": "tsconfig.json"})
    );
    assert!(frame["self_test"]["reply"]["files"].as_u64().unwrap() > 0);
    let rules = frame["rules"].as_object().unwrap();
    assert!(rules.contains_key("ASSIGNMENT"), "{frame}");
    // The core trusts the reply that it made: no rule names the producer.
    let named = frame["unsupported"]["rules"].to_string();
    assert!(!named.contains(PRODUCER_NOT_VERIFIED), "{named}");
}

fn attribute_repository(name: &str) -> Scratch {
    let root = repository(name);
    fs::write(root.join("archkeel.toml"), "[scan]\nlanguage = \"rust\"\nroots = [\"crates\"]\nnamespace = \"app\"\ncontract = \"architecture-contract.json\"\n").unwrap();
    let files = [
        ("crates/Cargo.toml", "[workspace]\nmembers = [\"example\", \"mac\"]\nresolver = \"2\"\n"),
        ("crates/example/Cargo.toml", "[package]\nname = \"example\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nmac = { path = \"../mac\" }\n"),
        ("crates/example/src/lib.rs", "pub mod a; pub mod b;\n"),
        // AD-466: the cited provenance page holds the one marked graph; one component draws no edge.
        ("docs/a.md", "<!-- archkeel-component-graph -->\n```mermaid\nflowchart LR\n```\n"),
        ("crates/example/src/a.rs", "pub fn x() {}\n"),
        ("crates/example/src/b.rs", "#[mac::hide] pub fn y() {}\n"),
        ("crates/mac/Cargo.toml", "[package]\nname = \"mac\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[lib]\nproc-macro = true\n"),
        ("crates/mac/src/lib.rs", "extern crate proc_macro;\n#[proc_macro_attribute]\npub fn hide(_: proc_macro::TokenStream, _: proc_macro::TokenStream) -> proc_macro::TokenStream { \"pub fn y() { crate::a::x(); }\".parse().unwrap() }\n#[proc_macro_derive(Hide)]\npub fn derive(_: proc_macro::TokenStream) -> proc_macro::TokenStream { \"pub fn generated() { crate::a::x(); }\".parse().unwrap() }\n"),
    ];
    for (name, text) in files {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    let component = json!({"id": "C-APP", "label": "app",
        "packages": ["app"], "responsibilities": ["Own the fixture."],
        "forbidden_responsibilities": [], "provenance": ["docs/a.md"]});
    let rule = json!({"id": "NO-HIDDEN", "kind": "forbidden_dependency",
        "source": "app.example.b", "target": "app.example.a",
        "include_type_checking": true,
        "rationale": "The hidden edge must not pass.", "provenance": ["docs/a.md"], "decided_by": "architect"});
    fs::write(
        root.join("architecture-contract.json"),
        json!({"schema_version": "2.1.0", "components": [component], "rules": [rule]}).to_string(),
    )
    .unwrap();
    root
}

#[test]
fn an_attribute_expansion_with_an_unseen_edge_cannot_pass() {
    let root = attribute_repository("attribute-expansion");
    for text in [
        "#[mac::hide] pub fn y() {}",
        "#[derive(mac::Hide)] pub struct S;",
    ] {
        fs::write(root.join("crates/example/src/b.rs"), text).unwrap();
        let (gap, _) = frame(&request(&root));
        assert_eq!(gap["rules"]["NO-HIDDEN"][1], "UNKNOWN", "{gap}");
        assert_eq!(gap["status"], "UNKNOWN");
        // No external dependencies: check each probe against the compiler without a registry.
        let checked = std::process::Command::new(env!("CARGO"))
            .args(["check", "--offline", "--quiet"])
            .env("PATH", env!("PATH"))
            .current_dir(root.join("crates"))
            .output()
            .unwrap();
        assert!(
            checked.status.success(),
            "{}",
            String::from_utf8_lossy(&checked.stderr)
        );
    }
    // A control with the written edge still fails; the gap must not erase evidence.
    fs::write(
        root.join("crates/example/src/b.rs"),
        "pub fn y() { crate::a::x(); }\n",
    )
    .unwrap();
    let (visible, _) = frame(&request(&root));
    assert_eq!(visible["rules"]["NO-HIDDEN"][1], "FAIL", "{visible}");
}

#[test]
fn invalid_utf8_cannot_make_a_complete_scan() {
    let root = attribute_repository("invalid-utf8");
    fs::write(
        root.join("crates/example/src/b.rs"),
        b"pub fn y() {} //\xff",
    )
    .unwrap();
    let (gap, _) = frame(&request(&root));
    assert_eq!(gap["rules"]["NO-HIDDEN"][1], "UNKNOWN", "{gap}");
    assert_eq!(gap["status"], "UNKNOWN");
}

#[test]
fn a_proven_registry_derive_exposes_its_forbidden_helper_edge() {
    let root = attribute_repository("known-derive-helper");
    let manifest = root.join("crates/example/Cargo.toml");
    let text = fs::read_to_string(&manifest).unwrap();
    fs::write(
        manifest,
        format!("{text}serde = {{ version = \"1.0\", features = [\"derive\"] }}\n"),
    )
    .unwrap();
    let lock = include_str!("../../../tests/rust_known_derives.lock")
        .replace("name = \"app\"", "name = \"example\"");
    fs::write(root.join("crates/Cargo.lock"), lock).unwrap();
    fs::write(root.join("crates/example/src/a.rs"), "use serde::Serialize; #[derive(Serialize)] pub struct S { #[serde(with = \"crate::b::helper\")] x: u8 }").unwrap();
    fs::write(root.join("crates/example/src/b.rs"), "pub mod helper {}").unwrap();
    let path = root.join("architecture-contract.json");
    let mut contract: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    contract["rules"][0]["source"] = json!("app.example.a");
    contract["rules"][0]["target"] = json!("app.example.b");
    fs::write(path, contract.to_string()).unwrap();
    let (found, _) = frame(&request(&root));
    assert_eq!(found["rules"]["NO-HIDDEN"][1], "FAIL", "{found}");
    assert_eq!(found["scope"], "complete", "{found}");
}

#[test]
fn unproved_derive_targets_hold_every_otherwise_pass_row_of_a_fixture() {
    let root = attribute_repository("glob-derive");
    fs::write(
        root.join("crates/example/src/b.rs"),
        "macro_rules! words { () => { pub struct Marker; pub use mac::Hide as Default; }; } words!();",
    )
    .unwrap();
    let path = root.join("architecture-contract.json");
    let mut contract: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let rules = contract["rules"].as_array_mut().unwrap();
    rules.push(json!({"id": "ASSIGNED", "kind": "complete_assignment", "source": "app",
        "rationale": "Every module has one owner.", "provenance": ["docs/a.md"], "decided_by": "architect"}));
    rules.push(json!({"id": "NO-CYCLES", "kind": "no_component_cycles", "level": "module",
        "rationale": "Modules have no cycle.", "provenance": ["docs/a.md"], "decided_by": "architect"}));
    fs::write(path, contract.to_string()).unwrap();
    for (import, status) in [("Marker", "PASS"), ("*", "UNKNOWN")] {
        fs::write(root.join("crates/example/src/a.rs"), format!("use crate::b::{import}; #[derive(Default)] pub struct S; pub fn x() {{}} fn marker(_: Marker) {{}}")).unwrap();
        let (found, _) = frame(&request(&root));
        let rows = found["rules"].as_object().unwrap();
        assert_eq!(rows.len(), 5, "{found}");
        for id in ["ASSIGNED", "NO-CYCLES", "NO-HIDDEN"] {
            assert_eq!(rows[id][1], status, "{found}");
        }
        assert_eq!(rows[&FixedRuntimeLoadRule::Standalone.id()][1], "PASS");
        // AD-2260 rules 9 and 12: this scan runs no compiler build, so the windows are not measured.
        // The windows row is UNKNOWN with the typed cause `no_receipt`, and it holds the run.
        assert_eq!(
            rows[&FixedRuntimeLoadRule::Standalone.windows_id()][1],
            "UNKNOWN",
            "{found}"
        );
        assert_eq!(
            found["unknown_kinds"]["WINDOWS-ACCEPTED"], "no_receipt",
            "{found}"
        );
        assert_eq!(found["status"], "UNKNOWN", "{found}");
        if status == "UNKNOWN" {
            assert!(
                found["scope"]
                    .as_str()
                    .unwrap()
                    .contains("app.example.a -> "),
                "{found}"
            );
        } else {
            assert_eq!(found["scope"], "complete", "{found}");
        }
    }
}

#[test]
fn a_scan_request_with_a_reply_or_a_trust_field_is_refused() {
    let root = repository("forged");
    for (field, value) in [
        ("reply", json!({"hex": "78"})),
        ("code_digest", json!(CODE_DIGEST)),
        ("producer", json!("trusted")),
        ("roots", json!(["src"])),
        ("collector_argv", json!(null)),
    ] {
        let mut forged = request(&root);
        forged[field] = value;
        let Err(error) = answer(forged.to_string().as_bytes()) else {
            unreachable_frame(field);
            continue;
        };
        assert!(
            error.to_string().contains("unknown field"),
            "{field}: {error}"
        );
    }
    let mut old = request(&root);
    old["protocol"] = json!("archkeel-core-check-2");
    assert!(answer(old.to_string().as_bytes())
        .err()
        .is_some_and(|error| error.to_string().contains("unknown protocol")));
}

fn unreachable_frame(field: &str) {
    assert_eq!(field, "", "the scan request accepts the field {field}");
}

#[test]
fn a_configuration_refusal_stops_but_a_git_claim_still_gives_a_gap() {
    let root = repository("refused");
    let config = root.join("archkeel.toml");
    let text = fs::read_to_string(&config).unwrap();
    fs::write(&config, format!("{text}collector_argv = [\"/x\"]\n")).unwrap();
    let (refusal, _) = frame(&request(&root));
    assert_eq!(refusal["outcome"], "refused");
    let reason = refusal["reason"].as_str().unwrap();
    assert!(reason.contains("collector") && reason.contains("/x"));
    let mut other = request(&root);
    other["git_head"] = json!("f".repeat(40));
    fs::write(&config, text).unwrap();
    let (frame, names_a_gap) = self::frame(&other);
    assert!(names_a_gap);
    let refused = frame["reason"].as_str().unwrap();
    assert!(
        refused.starts_with("collect: unsupported: git head: "),
        "{refused}"
    );
}

#[test]
fn a_native_directory_in_the_repository_and_the_path_change_nothing() {
    let root = repository("redirect");
    let (before, _) = frame(&request(&root));
    // A planted collector beside the sources and an empty PATH: the core starts no program.
    fs::create_dir_all(root.join("_native")).unwrap();
    fs::write(
        root.join("_native/archkeel-typescript-collector"),
        "#!/bin/sh\nexit 0\n",
    )
    .unwrap();
    let path = std::env::var_os("PATH");
    std::env::set_var("PATH", "");
    let (after, _) = frame(&request(&root));
    if let Some(path) = path {
        std::env::set_var("PATH", path);
    }
    assert_eq!(before["rules"], after["rules"]);
    assert_eq!(before["self_test"]["reply"], after["self_test"]["reply"]);
}

#[test]
fn the_core_loads_a_nested_contract_tree_once_before_collection() {
    let root = repository("inside");
    let path = root.join("architecture-contract.json");
    let mut contract: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    contract.as_object_mut().unwrap().remove("declarations");
    for item in contract["components"].as_array_mut().unwrap() {
        if item["label"] == "domain" {
            item["inside"] = json!("inside.json");
        }
    }
    fs::write(&path, contract.to_string()).unwrap();
    let starts = super::COLLECTION_STARTS.get();
    let (missing, _) = frame(&request(&root));
    assert_eq!(missing["outcome"], "refused");
    assert!(missing["reason"].as_str().unwrap().contains("inside.json"));
    assert_eq!(super::COLLECTION_STARTS.get(), starts);
    let component = json!({"id": "C-0", "label": "c0",
        "packages": ["shop.src.domain"], "responsibilities": ["Own it."],
        "forbidden_responsibilities": [], "provenance": ["docs/architecture/shop.md"],
        "inside": "nested.json"});
    let rule = json!({"id": "IN", "kind": "complete_assignment", "source": "shop.src.domain",
        "rationale": "r", "provenance": ["docs/architecture/shop.md"], "decided_by": "architect"});
    let inside = json!({"schema_version": "2.2.0", "components": [component], "rules": [rule]});
    let nested = json!({"schema_version": "2.2.0", "components": [], "rules": []});
    fs::write(root.join("inside.json"), inside.to_string()).unwrap();
    fs::write(root.join("nested.json"), nested.to_string()).unwrap();

    let mut root_only = request(&root);
    root_only["root_only"] = json!(true);
    let (refused, _) = frame(&root_only);
    assert_eq!(refused["outcome"], "refused");
    assert!(refused["reason"].as_str().unwrap().contains("inside.json"));
    assert_eq!(super::COLLECTION_STARTS.get(), starts);

    let parses = archkeel_contract::parse_count();
    let capability_decisions = crate::scan_contracts::CAPABILITY_DECISIONS.get();
    let (read, _) = frame(&request(&root));
    assert_eq!(archkeel_contract::parse_count(), parses + 3);
    assert_eq!(
        crate::scan_contracts::CAPABILITY_DECISIONS.get(),
        capability_decisions + 1
    );
    assert_eq!(super::COLLECTION_STARTS.get(), starts + 1);
    let rules = read["self_test"]["contract"]["rules"].as_object().unwrap();
    assert!(rules.keys().any(|rule| rule.ends_with("IN")), "{read}");
    let files = &read["self_test"]["collect"]["contract_files"];
    for (path, body) in [
        ("architecture-contract.json", contract),
        ("inside.json", inside),
        ("nested.json", nested),
    ] {
        let digest = archkeel_facts::identity::sha256_hex(body.to_string().as_bytes());
        assert_eq!(files[path], digest, "{read}");
    }
}
