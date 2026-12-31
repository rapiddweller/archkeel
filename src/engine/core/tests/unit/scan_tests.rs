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
        clean["self_test"]["collect"]["request"]["source"]["dirty"],
        false
    );
    fs::write(root.join("untracked.txt"), "new file").unwrap();
    let (dirty, _) = frame(&request);
    assert_eq!(
        dirty["self_test"]["collect"]["request"]["source"]["dirty"],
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
    let path = root.join(".archkeel.json");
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

pub(super) fn copy(from: &Path, to: &Path) {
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

#[test]
fn simultaneous_fixtures_with_the_same_name_are_independent() {
    let first = repository("same-case");
    fs::write(first.join("marker"), "first").unwrap();
    let second = repository("same-case");
    assert!(!second.join("marker").exists());
    assert_eq!(fs::read_to_string(first.join("marker")).unwrap(), "first");
}

pub(crate) fn fixture_repository(name: &str, fixture: &str) -> Scratch {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let next = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let root = Scratch(
        fs::canonicalize(std::env::temp_dir())
            .unwrap()
            .join(format!(
                "archkeel-core-scan-{next}-{name}-{}",
                std::process::id()
            )),
    );
    let _ = fs::remove_dir_all(&root);
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../fixtures")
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

pub(crate) fn request(root: &Path) -> serde_json::Value {
    json!({
        "protocol": "archkeel-core-scan-2",
        "mode": "verification",
        "root": root.to_str().unwrap(),
        "config": "archkeel.toml",
    })
}

pub(crate) fn frame(request: &serde_json::Value) -> (Value, bool) {
    let answered = answer(request.to_string().as_bytes()).unwrap();
    (answered.frame.json(), answered.names_a_gap)
}

#[test]
fn the_core_runs_the_collector_and_derives_the_request() {
    let root = repository("decide");
    import_only(&root);
    let before = archkeel_eval::testing::rule_execution_count();
    let before_by_rule = archkeel_eval::testing::rule_execution_counts();
    let (frame, _) = frame(&request(&root));
    assert_eq!(frame["mode"], "verification");
    assert_eq!(frame["outcome"], "completed");
    assert!(frame["contract_digest"].is_string());
    assert!(frame["status"].is_string());
    let rules = frame["self_test"]["contract"]["rules"].as_object().unwrap();
    assert_eq!(
        archkeel_eval::testing::rule_execution_count() - before,
        rules.len()
    );
    let after_by_rule = archkeel_eval::testing::rule_execution_counts();
    for rule in rules.keys() {
        assert_eq!(
            after_by_rule.get(rule).copied().unwrap_or_default()
                - before_by_rule.get(rule).copied().unwrap_or_default(),
            1,
            "{rule}"
        );
    }
    let derived = derived(&frame).unwrap();
    assert_eq!(derived["protocol_version"], "18.0.0");
    assert_eq!(derived["source"]["root"], root.to_str().unwrap());
    assert_eq!(
        derived["scope"],
        json!({"roots": ["src"], "namespace": "shop", "exclude_test_sources": true})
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

/// The one test that empties `PATH` takes the write side; each test that runs the compiler takes the
/// read side: a proven edge needs the compiler facts, and without `cargo` the rule reads UNKNOWN.
static PATH: std::sync::RwLock<()> = std::sync::RwLock::new(());

fn with_path() -> std::sync::RwLockReadGuard<'static, ()> {
    PATH.read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn attribute_repository(name: &str) -> Scratch {
    let root = repository(name);
    // The fixture is a TypeScript tree: its nodes name modules of another namespace and hold the
    // rules of a run that is not this one. Keep only the repository: every file below is written here.
    for entry in fs::read_dir(&root).unwrap().flatten() {
        if entry.file_name() != ".git" {
            let path = entry.path();
            if path.is_dir() {
                fs::remove_dir_all(path).unwrap();
            } else {
                fs::remove_file(path).unwrap();
            }
        }
    }
    fs::write(
        root.join("archkeel.toml"),
        "[scan]\nlanguage = \"rust\"\nroots = [\"crates\"]\nnamespace = \"app\"\n",
    )
    .unwrap();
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
    let rule = json!({"id": "NO-HIDDEN", "kind": "forbidden_dependency",
        "source": "app.example.b", "target": "app.example.a",
        "include_type_checking": true,
        "rationale": "The hidden edge must not pass.", "provenance": ["docs/a.md"], "decided_by": "architect"});
    let mut node = archkeel_contract::testing::node("app");
    node["rules"] = json!([rule]);
    fs::write(root.join(".archkeel.json"), node.to_string()).unwrap();
    lock(&root);
    root
}

/// The producer runs `cargo check --locked` and cargo never writes a lock into a scanned
/// repository: without one the compiler facts fail (`cargo_check_failed`) and a rule that needs
/// them reads UNKNOWN. The registry crates come from the cache of the workspace build.
fn lock(root: &Path) {
    let _ = fs::remove_file(root.join("crates/Cargo.lock"));
    // The cargo of the build: another test changes `PATH` in this process, so no lookup by name.
    let made = std::process::Command::new(env!("CARGO"))
        .args(["generate-lockfile", "--offline", "--manifest-path"])
        .arg(root.join("crates/Cargo.toml"))
        .output()
        .unwrap();
    assert!(
        made.status.success(),
        "{}",
        String::from_utf8_lossy(&made.stderr)
    );
}

/// Check the generated scratch workspace with isolated `CARGO_TARGET_DIR` so parallel tests
/// compiling `crates/mac` never collide on a shared target directory from the outer build.
pub(super) fn check_crates(root: &Path) -> std::process::Output {
    std::process::Command::new(env!("CARGO"))
        .args(["check", "--offline", "--quiet"])
        .env("PATH", env!("PATH"))
        .env("CARGO_TARGET_DIR", root.join("crates/target"))
        .current_dir(root.join("crates"))
        .output()
        .unwrap()
}

#[test]
fn an_attribute_expansion_with_an_unseen_edge_cannot_pass() {
    let _path = with_path();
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
        let checked = check_crates(&root);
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
    let _path = with_path();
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
    let _path = with_path();
    let root = attribute_repository("known-derive-helper");
    let manifest = root.join("crates/example/Cargo.toml");
    let text = fs::read_to_string(&manifest).unwrap();
    fs::write(
        manifest,
        format!("{text}serde = {{ version = \"1.0\", features = [\"derive\"] }}\n"),
    )
    .unwrap();
    lock(&root);
    fs::write(root.join("crates/example/src/a.rs"), "use serde::Serialize; #[derive(Serialize)] pub struct S { #[serde(with = \"crate::b::helper\")] x: u8 }").unwrap();
    // The compiler reads the code that the derive writes: the helper must be valid Rust.
    fs::write(
        root.join("crates/example/src/b.rs"),
        "pub mod helper { pub fn serialize<S: serde::Serializer>(_: &u8, s: S) -> Result<S::Ok, S::Error> { s.serialize_u8(0) } }",
    )
    .unwrap();
    let path = root.join(".archkeel.json");
    let mut contract: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    contract["rules"][0]["source"] = json!("app.example.a");
    contract["rules"][0]["target"] = json!("app.example.b");
    fs::write(path, contract.to_string()).unwrap();
    let (found, _) = frame(&request(&root));
    assert_eq!(found["rules"]["NO-HIDDEN"][1], "FAIL", "{found}");
    assert_eq!(found["scope"], "complete", "{found}");
}

#[test]
fn derive_alias_binding_is_distinct_from_expansion_and_glob_ambiguity() {
    // The derive's definition belongs to the loaded proc-macro, whose crate ID
    // differs from its metadata-only unit. A resolved alias proves no expansion.
    let _path = with_path();
    let root = attribute_repository("glob-derive");
    let path = root.join(".archkeel.json");
    let mut contract: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let rules = contract["rules"].as_array_mut().unwrap();
    rules.push(json!({"id": "ASSIGNED", "kind": "complete_assignment", "source": "app",
        "rationale": "Every module has one owner.", "provenance": ["docs/a.md"], "decided_by": "architect"}));
    rules.push(json!({"id": "NO-CYCLES", "kind": "no_component_cycles", "level": "module",
        "rationale": "Modules have no cycle.", "provenance": ["docs/a.md"], "decided_by": "architect"}));
    fs::write(&path, contract.to_string()).unwrap();
    let alias = "pub use mac::Hide as Default;";
    let derive = "#[derive(crate::b::Default)] pub struct Generated;";
    let scan = |import: &str, alias: &str, expansion: &str| {
        fs::write(
            root.join("crates/example/src/b.rs"),
            format!("macro_rules! words {{ () => {{ pub struct Marker; {alias} }}; }} words!(); {expansion}"),
        )
        .unwrap();
        fs::write(root.join("crates/example/src/a.rs"), format!("use crate::b::{import}; #[derive(Default)] pub struct S; pub fn x() {{}} fn marker(_: Marker) {{}}")).unwrap();
        frame(&request(&root)).0
    };
    for (import, alias, expansion, status) in [
        ("Marker", "", "", "PASS"),
        ("Marker", alias, derive, "UNKNOWN"),
        ("*", alias, "", "UNKNOWN"),
        ("Marker", alias, "", "PASS"),
    ] {
        let found = scan(import, alias, expansion);
        assert_derive_rules(&found, status, import == "*", !expansion.is_empty());
    }

    // Reject the alias dependency itself even when no code invokes it.
    contract["rules"][0]["target"] = json!("app.mac");
    fs::write(path, contract.to_string()).unwrap();
    let found = scan("Marker", alias, "");
    assert_eq!(found["rules"]["NO-HIDDEN"][1], "FAIL", "{found}");
    let edge = &found["details"]["NO-HIDDEN"][0];
    assert_eq!(edge["source"], "app.example.b");
    assert_eq!(edge["target"], "app.mac");
    assert!(edge["evidence"][0].is_string());
}

fn assert_derive_rules(found: &Value, status: &str, refused: bool, expanded: bool) {
    let text = found.to_string();
    let rows = found["rules"].as_object().unwrap();
    assert_eq!(rows.len(), 5, "{found}");

    // Without compiler facts the written code decides: a derive's expansion holds no rule (AD-4107).
    let rest = if refused { "UNKNOWN" } else { "PASS" };
    let hidden = if refused { "PASS" } else { status };
    let windows = FixedRuntimeLoadRule::Standalone.windows_id();
    let runtime = FixedRuntimeLoadRule::Standalone.id();
    for (id, expected) in [
        ("NO-CYCLES", status),
        ("NO-HIDDEN", hidden),
        ("ASSIGNED", "PASS"),
        (runtime.as_str(), "PASS"),
        (windows.as_str(), rest),
    ] {
        assert_eq!(rows[id][1], expected, "{id} {found}");
    }
    assert_eq!(text.contains("cargo_check_failed"), refused, "{found}");
    assert_eq!(found["status"], status, "{found}");
    assert!(!text.contains("missing_module_binding"), "{found}");
    if expanded {
        let blockers = found["explain"]["blockers"].as_array().unwrap();
        for id in ["NO-CYCLES", "NO-HIDDEN"] {
            assert!(
                blockers.iter().any(|row| row["kind"] == "written_site"
                    && row["rules"]
                        .as_array()
                        .is_some_and(|rules| rules.iter().any(|rule| rule == id))
                    && row["written_cause"] == "macro_generated"
                    && row["evidence"][0].is_string()),
                "{found}"
            );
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
