// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The system run over parts of several profiles (`fixtures/U-mixed`), and the refusals and the exclusion safety of
//! the run: each case with the real core.

use std::fs;
use std::path::Path;

use serde_json::{json, Value};

use super::parts_tests::{node, repo, summary, system, verdict, write};
use super::tests::{fixture_repository, frame, request};

fn mixed(name: &str) -> super::tests::Scratch {
    fixture_repository(name, "U-mixed")
}

fn system_mixed(root: &Path) -> Value {
    let mut asked = request(root);
    asked["system"] = json!(true);
    asked["config"] = json!("py/src/p/archkeel.toml");
    frame(&asked).0
}

/// A Python part and a TypeScript part under one root: one evaluation decides the whole contract. The construct rule
/// is over the Python source, so the TypeScript collector, which examines no construct, holds nothing back.
#[test]
fn a_rule_over_the_python_source_is_decided_beside_a_typescript_part() {
    let root = mixed("mixed-a");
    let frame = system_mixed(&root);
    assert_eq!(frame["status"], "PASS", "{}", summary(&frame));
    for rule in ["PY-NO-ASSERT", "REQUIRES", "CYCLES", "WINDOWS-ACCEPTED"] {
        assert_eq!(verdict(&frame, rule), "PASS", "{rule}: {}", summary(&frame));
    }
    // Every profile is named in the coverage of the run.
    let parts: Vec<&str> = frame["coverage"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["part"].as_str().unwrap())
        .collect();
    assert_eq!(parts, ["py", "web"]);
}

/// The same rule still FAILs at its site in the Python part.
#[test]
fn a_construct_of_the_python_part_fails_at_its_site_in_a_mixed_system() {
    let root = mixed("mixed-b");
    fs::write(
        root.join("py/src/p/x.py"),
        "def run():\n    assert True\n    return 1\n",
    )
    .unwrap();
    let frame = system_mixed(&root);
    assert_eq!(
        verdict(&frame, "PY-NO-ASSERT"),
        "FAIL",
        "{}",
        summary(&frame)
    );
    assert_eq!(frame["status"], "FAIL");
    assert!(
        frame["details"].to_string().contains("p.x"),
        "{}",
        frame["details"]
    );
}

/// A rule over the TypeScript source is refused by name: the TypeScript collector examines no construct.
#[test]
fn a_construct_rule_over_the_typescript_source_is_refused_by_its_part() {
    let root = mixed("mixed-c");
    let mut shop = node(&root, ".archkeel.json");
    shop["rules"].as_array_mut().unwrap().push(json!({"id": "TS-NO-ASSERT", "kind": "forbidden_construct",
        "source": "t", "constructs": ["assert"], "rationale": "No assert.", "provenance": ["docs/target.md"],
        "decided_by": "architect"}));
    write(&root, ".archkeel.json", &shop);
    let frame = system_mixed(&root);
    assert_eq!(frame["outcome"], "refused", "{frame}");
    let reason = frame["reason"].as_str().unwrap();
    assert!(
        reason.contains("part web") && reason.contains("TS-NO-ASSERT"),
        "{reason}"
    );
}

/// A dependency across the profiles is declared and not inferred: a grant from the web part to the Python part adds
/// no violation, and the run does not claim that it measured the edge.
#[test]
fn a_declared_dependency_across_the_profiles_is_neither_a_violation_nor_a_measured_edge() {
    let root = mixed("mixed-d");
    let mut web = node(&root, "ts/src/t/.archkeel.json");
    web["requires"] = json!([{"component": "py", "rationale": "Call the Python service over HTTP.", "through": [], "modules": ["p.x"]}]);
    let mut py = node(&root, "py/src/p/.archkeel.json");
    py["modules"] = json!(["p.x"]);
    write(&root, "ts/src/t/.archkeel.json", &web);
    write(&root, "py/src/p/.archkeel.json", &py);
    let frame = system_mixed(&root);
    assert_eq!(frame["status"], "PASS", "{}", summary(&frame));
    assert_eq!(frame["violations"].as_object().map(|m| m.len()), Some(0));
}

fn with_python_not_ts(root: &Path) {
    let mut shop = node(root, ".archkeel.json");
    shop["rules"].as_array_mut().unwrap().push(json!({"id": "PY-NOT-TS", "kind": "forbidden_dependency",
        "source": "p", "target": "t", "include_type_checking": true, "rationale": "Python must not import TypeScript.",
        "provenance": ["docs/target.md"], "decided_by": "architect"}));
    write(root, ".archkeel.json", &shop);
}

/// No import fact joins two languages: a dependency rule over a Python source and a TypeScript target is UNKNOWN and
/// names its rule id. It is never PASS or FAIL from nothing.
#[test]
fn a_dependency_rule_across_the_profiles_is_unknown_and_names_its_rule() {
    let root = mixed("mixed-e");
    with_python_not_ts(&root);
    let frame = system_mixed(&root);
    assert_eq!(
        verdict(&frame, "PY-NOT-TS"),
        "UNKNOWN",
        "{}",
        summary(&frame)
    );
    assert_eq!(frame["status"], "UNKNOWN");
    assert!(
        summary(&frame).contains("PY-NOT-TS needs code-level evidence"),
        "{}",
        summary(&frame)
    );
}

/// A declared `requires` across the profiles is no measured edge: the rule stays UNKNOWN beside it.
#[test]
fn a_declared_requires_does_not_decide_a_dependency_rule_across_the_profiles() {
    let root = mixed("mixed-f");
    with_python_not_ts(&root);
    let mut web = node(&root, "ts/src/t/.archkeel.json");
    web["requires"] = json!([{"component": "py", "rationale": "Call the Python service over HTTP.", "through": [], "modules": ["p.x"]}]);
    let mut py = node(&root, "py/src/p/.archkeel.json");
    py["modules"] = json!(["p.x"]);
    write(&root, "py/src/p/.archkeel.json", &py);
    write(&root, "ts/src/t/.archkeel.json", &web);
    let frame = system_mixed(&root);
    assert_eq!(
        verdict(&frame, "PY-NOT-TS"),
        "UNKNOWN",
        "{}",
        summary(&frame)
    );
}

/// A symbol-level port of the Python part is no concern of the TypeScript part: its collector refuses only the
/// symbol ports of its own namespace.
#[test]
fn a_symbol_port_of_the_python_part_does_not_refuse_the_typescript_part() {
    let root = mixed("mixed-g");
    let mut py = node(&root, "py/src/p/.archkeel.json");
    py["provides"] = json!([{"id": "api", "operations": [{"name": "run", "binding": "p.x:run"}]}]);
    let mut web = node(&root, "ts/src/t/.archkeel.json");
    web["requires"] = json!([{"component": "py", "rationale": "Call the Python service.", "through": ["api.run"]}]);
    write(&root, "py/src/p/.archkeel.json", &py);
    write(&root, "ts/src/t/.archkeel.json", &web);
    let frame = system_mixed(&root);
    assert_ne!(frame["outcome"], "refused", "{frame}");
}

/// A window belongs to ITS part: in a system of two parts that each hold one window, the window carries the component
/// and the file of its own part, and the fact that binds it lies in the coverage of that part and of no other.
#[test]
fn a_window_stays_bound_to_the_facts_and_the_file_of_its_part() {
    let root = repo("system-window");
    fs::write(
        root.join("alpha/src/a/x.py"),
        "def run():\n    exec(\"1\")\n    return 1\n",
    )
    .unwrap();
    fs::write(
        root.join("beta/src/b/y.py"),
        "import a.x\n\n\ndef go():\n    exec(\"2\")\n    return a.x.run()\n",
    )
    .unwrap();
    let frame = system(&root);
    let windows = frame["windows"]["WINDOWS-ACCEPTED"].as_array().unwrap();
    assert_eq!(windows.len(), 2, "{}", frame["windows"]);
    let coverage = frame["coverage"].as_array().unwrap();
    let files_of = |part: &str| -> Vec<Value> {
        let row = coverage
            .iter()
            .find(|row| row["part"] == part)
            .expect("the coverage of the part");
        row["source_observations"]["files"]
            .as_array()
            .unwrap()
            .clone()
    };
    for (part, other) in [("alpha", "beta"), ("beta", "alpha")] {
        let own: Vec<&Value> = windows
            .iter()
            .filter(|w| {
                w["file"]
                    .as_str()
                    .is_some_and(|f| f.starts_with(&format!("{part}/")))
            })
            .collect();
        assert_eq!(own.len(), 1, "one window in {part}: {windows:?}");
        let component = &own[0]["component"];
        assert_eq!(component["component_id"], part, "{part}: {component}");
        let bound = |files: Vec<Value>| {
            files.iter().any(|file| {
                file["id"] == component["module_fact_id"]
                    && file["evidence_id"] == component["evidence"]
            })
        };
        assert!(
            bound(files_of(part)),
            "{part}: the fact is not in its own coverage"
        );
        assert!(
            !bound(files_of(other)),
            "{part}: the fact is in the coverage of {other}"
        );
    }
}

fn refusal(frame: &Value) -> String {
    assert_eq!(frame["outcome"], "refused", "{frame}");
    frame["reason"].as_str().unwrap().to_owned()
}

/// (b1) An invalid node in a LATER part refuses the whole run by its path, before any part is collected.
#[test]
fn an_invalid_node_of_a_later_part_refuses_the_run_before_any_collection() {
    let root = repo("system-b1");
    let mut beta = node(&root, "beta/src/b/.archkeel.json");
    beta["unknown_key"] = json!(true);
    write(&root, "beta/src/b/.archkeel.json", &beta);
    let before = super::COLLECTION_STARTS.get();
    let reason = refusal(&system(&root));
    assert!(
        reason.contains("beta/src/b/.archkeel.json") && reason.contains("unknown_key"),
        "{reason}"
    );
    assert_eq!(
        super::COLLECTION_STARTS.get(),
        before,
        "a part was collected"
    );
}

/// (b2) A part configuration that names an external collector refuses the run by the id of the part: the core runs
/// only its own collector.
#[test]
fn a_part_configuration_naming_an_external_collector_refuses_the_run_by_its_part() {
    let root = repo("system-b3");
    let config = fs::read_to_string(root.join("beta/src/b/archkeel.toml")).unwrap();
    fs::write(
        root.join("beta/src/b/archkeel.toml"),
        format!("{config}\ncollector_argv = [\"/unused\"]\n"),
    )
    .unwrap();
    let before = super::COLLECTION_STARTS.get();
    let reason = refusal(&system(&root));
    assert!(
        reason.contains("part beta") && reason.contains("the configured collector"),
        "{reason}"
    );
    assert_eq!(
        super::COLLECTION_STARTS.get(),
        before,
        "a part was collected"
    );
}

/// (b3) A rule that the core cannot decide for the profile of its source is refused by its rule id.
#[test]
fn a_rule_that_a_profile_cannot_decide_is_refused_by_its_rule_id() {
    let root = fixture_repository("system-b4", "U-two-ts");
    let mut shop = node(&root, ".archkeel.json");
    shop["rules"].as_array_mut().unwrap().push(json!({"id": "SYMBOL", "kind": "forbidden_dependency",
        "source": "ua", "target": "ub", "target_symbol": "item", "include_type_checking": true,
        "rationale": "Keep the boundary.", "provenance": ["docs/target.md"], "decided_by": "architect"}));
    write(&root, ".archkeel.json", &shop);
    let mut asked = request(&root);
    asked["system"] = json!(true);
    asked["config"] = json!("alpha/src/a/archkeel.toml");
    let reason = refusal(&frame(&asked).0);
    assert!(reason.contains("SYMBOL"), "{reason}");
}

fn exclude(root: &Path, paths: Value) {
    let mut shop = node(root, ".archkeel.json");
    shop["scan"] = json!({"exclude": paths});
    write(root, ".archkeel.json", &shop);
}

/// (e) The frame shows what the node walk skipped: the exclude list and the number of node files, so a reader sees
/// what the tree does not hold. A foreign root contract in an excluded directory is skipped without a refusal.
#[test]
fn the_frame_shows_the_exclude_list_and_the_skipped_node_files() {
    let root = mixed("mixed-x1");
    let mut foreign = json!({"schema": "archkeel-contract-6", "id": "fixture", "responsibilities": ["A fixture."],
        "rules": []});
    foreign["rules"] = json!([]);
    fs::create_dir_all(root.join("fixtures/demo")).unwrap();
    write(&root, "fixtures/demo/.archkeel.json", &foreign);
    exclude(&root, json!(["fixtures/demo", "node_modules"]));
    let frame = system_mixed(&root);
    assert_ne!(frame["outcome"], "refused", "{frame}");
    assert_eq!(
        frame["self_test"]["node_walk"],
        json!({"excluded": ["fixtures/demo", "node_modules"], "node_files_skipped": 1})
    );
}

/// (e) An exclude that would hide a component of THIS tree refuses the run by the component and its path.
#[test]
fn an_exclude_that_hides_a_component_of_the_tree_refuses_the_run_by_name() {
    let root = mixed("mixed-x2");
    exclude(&root, json!(["ts/src/t"]));
    let reason = refusal(&system_mixed(&root));
    assert!(
        reason.contains("exclude hides component web at ts/src/t"),
        "{reason}"
    );
}

fn interface_rule(root: &Path) {
    let mut shop = node(root, ".archkeel.json");
    shop["rules"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id": "IFACE", "kind": "interface_boundary",
        "rationale": "Use only what a provider publishes.", "provenance": ["docs/target.md"],
        "decided_by": "architect"}));
    write(root, ".archkeel.json", &shop);
}

fn grant_without_operations(root: &Path, consumer: &str, provider: &str) {
    let mut beta = node(root, consumer);
    beta["requires"] = json!([{"component": provider, "rationale": "Use it.", "through": []}]);
    write(root, consumer, &beta);
}

/// AD-2260 rule 4: a provider without `provides` publishes nothing, so each import into it crosses a boundary that
/// nothing opens. The crossing is a violation of `interface_boundary` and never a vacuous PASS (Python).
#[test]
fn an_import_into_a_python_provider_without_provides_is_a_private_import() {
    for (name, user) in [
        (
            "sym",
            "from a.x import run\n\n\ndef go():\n    return run()\n",
        ),
        ("mod", "import a.x\n\n\ndef go():\n    return a.x.run()\n"),
    ] {
        let root = repo(&format!("system-iface-py-{name}"));
        interface_rule(&root);
        let mut alpha = node(&root, "alpha/src/a/.archkeel.json");
        alpha.as_object_mut().unwrap().remove("modules");
        write(&root, "alpha/src/a/.archkeel.json", &alpha);
        grant_without_operations(&root, "beta/src/b/.archkeel.json", "alpha");
        fs::write(root.join("beta/src/b/y.py"), user).unwrap();
        let frame = system(&root);
        assert_eq!(
            verdict(&frame, "IFACE"),
            "FAIL",
            "{name}: {}",
            summary(&frame)
        );
        let row = &frame["details"]["IFACE"][0];
        assert_eq!(
            row["cause"], "missing provider publication",
            "{name}: {row}"
        );
        assert_eq!(
            (
                row["source_component"].as_str(),
                row["target_component"].as_str()
            ),
            (Some("beta"), Some("alpha")),
            "{name}"
        );
    }
}

/// TypeScript: the collector states no interface boundary at import level, so the rule is held by its named gap. It is
/// never a vacuous PASS beside a provider that publishes nothing.
#[test]
fn an_import_into_a_typescript_provider_without_provides_is_held_and_never_passes() {
    let root = fixture_repository("system-iface-ts", "U-two-ts");
    interface_rule(&root);
    grant_without_operations(&root, "beta/src/b/.archkeel.json", "alpha");
    let mut asked = request(&root);
    asked["system"] = json!(true);
    asked["config"] = json!("alpha/src/a/archkeel.toml");
    let frame = frame(&asked).0;
    assert_eq!(verdict(&frame, "IFACE"), "UNKNOWN", "{}", summary(&frame));
    assert!(
        frame["rule_holds"]["IFACE"]
            .to_string()
            .contains("incomplete scope"),
        "{}",
        frame["rule_holds"]
    );
}

/// Default-deny (AD-2260 rule 4: an absent or empty list publishes nothing). The provider `alpha` is used by `beta`
/// through the one operation `run`. One plant for each case; the real core decides.
fn deny_plant(name: &str, provides: Option<Value>, through: &[&str], user: &str) -> Value {
    let root = repo(name);
    interface_rule(&root);
    let mut alpha = node(&root, "alpha/src/a/.archkeel.json");
    alpha.as_object_mut().unwrap().remove("modules");
    if let Some(provides) = provides {
        alpha["provides"] = provides;
    }
    write(&root, "alpha/src/a/.archkeel.json", &alpha);
    let mut beta = node(&root, "beta/src/b/.archkeel.json");
    beta["requires"] = json!([{"component": "alpha", "rationale": "Use it.", "through": through}]);
    write(&root, "beta/src/b/.archkeel.json", &beta);
    fs::write(
        root.join("alpha/src/a/z.py"),
        "def other():\n    return 2\n",
    )
    .unwrap();
    fs::write(root.join("beta/src/b/y.py"), user).unwrap();
    system(&root)
}

const LISTED: fn() -> Value =
    || json!([{"id": "api", "operations": [{"name": "run", "binding": "a.x:run"}]}]);

#[test]
fn default_deny_a_permitted_operation_passes() {
    let frame = deny_plant(
        "deny-1",
        Some(LISTED()),
        &["api.run"],
        "from a.x import run\n\n\ndef go():\n    return run()\n",
    );
    assert_eq!(verdict(&frame, "IFACE"), "PASS", "{}", summary(&frame));
}

#[test]
fn default_deny_a_non_permitted_operation_of_a_provider_with_a_list_fails() {
    let frame = deny_plant(
        "deny-2",
        Some(LISTED()),
        &["api.run"],
        "from a.z import other\n\n\ndef go():\n    return other()\n",
    );
    assert_eq!(verdict(&frame, "IFACE"), "FAIL", "{}", summary(&frame));
    assert_eq!(
        frame["details"]["IFACE"][0]["cause"],
        "missing provider publication"
    );
}

#[test]
fn default_deny_a_provider_without_provides_fails() {
    let frame = deny_plant(
        "deny-4",
        None,
        &[],
        "from a.x import run\n\n\ndef go():\n    return run()\n",
    );
    assert_eq!(verdict(&frame, "IFACE"), "FAIL", "{}", summary(&frame));
    assert_eq!(
        frame["details"]["IFACE"][0]["cause"],
        "missing provider publication"
    );
}

#[test]
fn default_deny_a_provider_with_an_empty_provides_list_is_refused_or_fails() {
    let frame = deny_plant(
        "deny-3",
        Some(json!([])),
        &[],
        "from a.x import run\n\n\ndef go():\n    return run()\n",
    );
    println!(
        "PROBE-EMPTY {} outcome {} reason {}",
        summary(&frame),
        frame["outcome"],
        frame["reason"]
    );
    if frame["outcome"] == "refused" {
        return;
    }
    assert_eq!(verdict(&frame, "IFACE"), "FAIL", "{}", summary(&frame));
}
