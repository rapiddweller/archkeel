// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The system run over a repository of two Python parts (`fixtures/U-two-parts`): each part collects with its own
//! configuration, the parts join, and Eval decides once.

use std::fs;
use std::path::Path;

use serde_json::{json, Value};

use super::tests::{fixture_repository, frame, request};

fn system(root: &Path) -> Value {
    let mut asked = request(root);
    asked["system"] = json!(true);
    asked["config"] = json!("alpha/src/a/archkeel.toml");
    frame(&asked).0
}

fn summary(frame: &Value) -> String {
    format!(
        "status {} rules {} violations {} holds {}",
        frame["status"], frame["rules"], frame["violations"], frame["rule_holds"]
    )
}

fn node(root: &Path, path: &str) -> Value {
    serde_json::from_slice(&fs::read(root.join(path)).unwrap()).unwrap()
}

fn write(root: &Path, path: &str, value: &Value) {
    fs::write(root.join(path), value.to_string()).unwrap();
}

fn repo(name: &str) -> super::tests::Scratch {
    fixture_repository(name, "U-two-parts")
}

fn verdict<'a>(frame: &'a Value, rule: &str) -> &'a Value {
    &frame["rules"][rule][1]
}

/// (a) A valid system: every rule PASS from one evaluation, every part named in the coverage and the self-test.
#[test]
fn a_valid_system_passes_and_every_part_is_named_in_the_frame() {
    let root = repo("system-a");
    let frame = system(&root);
    assert_eq!(frame["status"], "PASS", "{}", summary(&frame));
    for rule in ["REQUIRES", "CYCLES", "WINDOWS-ACCEPTED"] {
        assert_eq!(verdict(&frame, rule), "PASS", "{rule}");
    }
    let parts: Vec<&str> = frame["coverage"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["part"].as_str().unwrap())
        .collect();
    assert_eq!(parts, ["alpha", "beta"]);
    // The self-test lists the request and the contract files of EVERY part, tagged by part.
    assert!(frame["self_test"]["collect"]["request"].is_object());
    assert_eq!(frame["self_test"]["parts"][0]["part"], "beta");
    assert!(frame["self_test"]["parts"][0]["collect"]["request"].is_object());
    // The measures of one part do not state the system.
    assert_eq!(frame["measures_state"], "NOT_MEASURED");
    assert!(frame["measures"].is_null());
}

/// The old paired-run guarantee: every rule of the contract runs ONCE in a run of several parts. One evaluation decides
/// the complete contract; no part decides its own rules.
#[test]
fn each_rule_of_the_contract_runs_once_in_a_system_run() {
    let root = repo("system-once");
    let before = archkeel_eval::rule_execution_count();
    let frame = system(&root);
    let declared = frame["self_test"]["contract"]["rules"]
        .as_object()
        .unwrap()
        .len();
    assert!(declared >= 2, "{}", summary(&frame));
    assert_eq!(archkeel_eval::rule_execution_count() - before, declared);
}

/// (c) A dependency across the parts that no `requires` grants: FAIL at the import site of the other part.
#[test]
fn an_unauthorized_dependency_across_the_parts_fails_at_its_site() {
    let root = repo("system-c");
    let mut beta = node(&root, "beta/src/b/.archkeel.json");
    beta.as_object_mut().unwrap().remove("requires");
    write(&root, "beta/src/b/.archkeel.json", &beta);
    let frame = system(&root);
    assert_eq!(frame["status"], "FAIL", "{}", summary(&frame));
    assert_eq!(verdict(&frame, "REQUIRES"), "FAIL");
    assert_eq!(verdict(&frame, "CYCLES"), "PASS");
    assert_eq!(frame["violations"]["REQUIRES"], 1);
    let detail = &frame["details"]["REQUIRES"][0];
    assert_eq!(detail["source_component"], "beta");
    assert_eq!(detail["target_component"], "alpha");
    assert_eq!(
        (&detail["source"], &detail["target"]),
        (&json!("b.y"), &json!("a.x"))
    );
    // The evidence of the import resolves to the line of the other part's file.
    let evidence = detail["evidence"][0].as_str().unwrap();
    assert_eq!(frame["locations"][evidence]["path"], "beta/src/b/y.py");
}

/// (b) A cycle that exists only across the parts: neither part sees it alone.
#[test]
fn a_cycle_only_across_the_parts_fails_with_the_rule_and_the_cycle() {
    let root = repo("system-b");
    fs::write(
        root.join("alpha/src/a/x.py"),
        "import b.y\n\n\ndef run():\n    return 1\n",
    )
    .unwrap();
    let mut alpha = node(&root, "alpha/src/a/.archkeel.json");
    alpha["requires"] =
        json!([{"component": "beta", "rationale": "Use it.", "through": [], "modules": ["b.y"]}]);
    write(&root, "alpha/src/a/.archkeel.json", &alpha);
    let mut beta = node(&root, "beta/src/b/.archkeel.json");
    beta["modules"] = json!(["b.y"]);
    write(&root, "beta/src/b/.archkeel.json", &beta);
    let frame = system(&root);
    assert_eq!(frame["status"], "FAIL", "{}", summary(&frame));
    assert_eq!(verdict(&frame, "CYCLES"), "FAIL");
    assert_eq!(frame["violations"]["CYCLES"], 1);
    let cycle = frame["details"]["CYCLES"].to_string();
    assert!(cycle.contains("alpha") && cycle.contains("beta"), "{cycle}");
}

/// (d) A component that no part covers is never a reduced scope: UNKNOWN with the coverage hold, never PASS.
#[test]
fn a_component_without_a_part_configuration_holds_the_run_and_is_never_a_pass() {
    let root = repo("system-d1");
    fs::remove_file(root.join("beta/src/b/archkeel.toml")).unwrap();
    let frame = system(&root);
    assert_eq!(frame["status"], "UNKNOWN", "{}", summary(&frame));
    for rule in ["REQUIRES", "CYCLES"] {
        assert_eq!(verdict(&frame, rule), "UNKNOWN", "{rule}");
        assert!(
            frame["rule_holds"][rule]
                .to_string()
                .contains("outside the scan roots"),
            "{rule}"
        );
    }
}

/// (d) A part whose configuration fails refuses the whole run by the id of the part.
#[test]
fn a_part_with_a_broken_configuration_refuses_the_system_by_its_id() {
    let root = repo("system-d2");
    fs::write(
        root.join("beta/src/b/archkeel.toml"),
        "[scan]\nroots_typo = []\n",
    )
    .unwrap();
    let frame = system(&root);
    assert_eq!(frame["outcome"], "refused", "{frame}");
    assert!(
        frame["reason"].as_str().unwrap().contains("part beta"),
        "{frame}"
    );
    assert!(frame.get("status").is_none());
}

/// (f) A proven violation beside incomplete evidence: FAIL, with the hold of the component that no part covers.
#[test]
fn a_proven_violation_beside_an_uncovered_component_is_fail_with_the_hold() {
    let root = repo("system-f");
    let mut beta = node(&root, "beta/src/b/.archkeel.json");
    beta.as_object_mut().unwrap().remove("requires");
    write(&root, "beta/src/b/.archkeel.json", &beta);
    fs::create_dir_all(root.join("gamma/src/g")).unwrap();
    write(
        &root,
        "gamma/src/g/.archkeel.json",
        &json!({"schema": "archkeel-contract-6", "id": "gamma", "responsibilities": ["Own the gamma modules."]}),
    );
    fs::write(root.join("gamma/src/g/__init__.py"), "").unwrap();
    let frame = system(&root);
    assert_eq!(verdict(&frame, "REQUIRES"), "FAIL", "{}", summary(&frame));
    assert_eq!(frame["status"], "FAIL");
    assert!(
        frame["rule_holds"]["REQUIRES"]
            .to_string()
            .contains("outside the scan roots"),
        "{}",
        summary(&frame)
    );
}

/// (h) An import of another part is no external dependency: `complete_external_scope` over the importing part does not
/// ask for its declaration. The Python profile reads targets by module, so the join needs no inference for it.
#[test]
fn an_import_of_another_part_is_not_an_external_dependency() {
    let root = repo("system-h");
    let mut shop = node(&root, ".archkeel.json");
    shop["rules"].as_array_mut().unwrap().push(json!({"id": "EXTERNAL", "kind": "complete_external_scope",
        "source": "b", "rationale": "Declare each external dependency.", "provenance": ["docs/target.md"],
        "decided_by": "architect"}));
    write(&root, ".archkeel.json", &shop);
    let frame = system(&root);
    assert_eq!(verdict(&frame, "EXTERNAL"), "PASS", "{}", summary(&frame));
    assert_eq!(frame["status"], "PASS", "{}", summary(&frame));
}

/// (i) A TypeScript import across the parts: the collector reports the file of the other part as a gap ("outside the
/// selected source scope"), not as an external package. The run is UNKNOWN by that named gap, never PASS: the join
/// infers nothing from it.
#[test]
fn a_typescript_import_across_the_parts_holds_the_run_by_its_named_gap() {
    let root = fixture_repository("system-ts", "U-two-ts");
    let mut asked = request(&root);
    asked["system"] = json!(true);
    asked["config"] = json!("alpha/src/a/archkeel.toml");
    let frame = frame(&asked).0;
    assert_eq!(frame["status"], "UNKNOWN", "{}", summary(&frame));
    for rule in ["REQUIRES", "CYCLES"] {
        assert_eq!(verdict(&frame, rule), "UNKNOWN", "{rule}");
    }
    let gaps = frame["collection_gaps"].as_array().unwrap();
    let gap = gaps
        .iter()
        .find(|gap| gap["kind"] == "source_resolution_gap")
        .expect("the gap of the import across the parts");
    assert_eq!(gap["part"], "beta");
    assert!(
        gap["reason"].as_str().unwrap().contains("alpha/src/a/x.ts"),
        "{gap}"
    );
}

/// A `file_size` rule at the root judges the files of every part: an oversized file of the second part is the FAIL.
#[test]
fn an_oversized_file_of_the_second_part_fails_the_file_size_rule_by_its_path() {
    let root = repo("system-size");
    let mut shop = node(&root, ".archkeel.json");
    shop["rules"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id": "SIZE", "kind": "file_size",
        "source": {"include": ["**/*.py"]}, "max_lines": 5, "rationale": "Keep files short.",
        "provenance": ["docs/target.md"], "decided_by": "architect"}));
    write(&root, ".archkeel.json", &shop);
    fs::write(root.join("beta/src/b/big.py"), "x = 1\n".repeat(9)).unwrap();
    let frame = system(&root);
    assert_eq!(verdict(&frame, "SIZE"), "FAIL", "{}", summary(&frame));
    assert!(
        frame["details"]["SIZE"]
            .to_string()
            .contains("beta/src/b/big.py"),
        "{}",
        frame["details"]
    );
    // The files of the first part are judged as well: the verdict does not come from one part only.
    assert_eq!(frame["file_sizes"]["SIZE"]["lines"]["alpha/src/a/x.py"], 2);
}

/// The construct evidence of parts of one profile is united: a `forbidden_construct` rule over both parts is decided
/// (PASS on a clean system, FAIL at the site of a construct in the second part), never held `no_receipt`.
#[test]
fn a_forbidden_construct_rule_is_decided_across_the_parts() {
    let rule = |id: &str, source: &str| {
        json!({"id": id, "kind": "forbidden_construct", "source": source, "constructs": ["assert"],
            "rationale": "No assert.", "provenance": ["docs/target.md"], "decided_by": "architect"})
    };
    let root = repo("system-construct");
    let mut shop = node(&root, ".archkeel.json");
    let rules = shop["rules"].as_array_mut().unwrap();
    rules.push(rule("NO-ASSERT-A", "a"));
    rules.push(rule("NO-ASSERT-B", "b"));
    write(&root, ".archkeel.json", &shop);
    let clean = system(&root);
    for id in ["NO-ASSERT-A", "NO-ASSERT-B"] {
        assert_eq!(verdict(&clean, id), "PASS", "{id}: {}", summary(&clean));
    }
    assert_eq!(clean["status"], "PASS", "{}", summary(&clean));
    fs::write(
        root.join("beta/src/b/y.py"),
        "import a.x\n\n\ndef go():\n    assert a.x.run()\n",
    )
    .unwrap();
    let dirty = system(&root);
    assert_eq!(
        verdict(&dirty, "NO-ASSERT-B"),
        "FAIL",
        "{}",
        summary(&dirty)
    );
    assert_eq!(verdict(&dirty, "NO-ASSERT-A"), "PASS");
}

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
