// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The system run over a repository of two Python parts (`fixtures/U-two-parts`): each part collects with its own
//! configuration, the parts join, and Eval decides once.

use std::fs;
use std::path::Path;

use serde_json::{json, Value};

use super::tests::{fixture_repository, frame, request};

pub(super) fn system(root: &Path) -> Value {
    let mut asked = request(root);
    asked["system"] = json!(true);
    asked["config"] = json!("alpha/src/a/archkeel.toml");
    frame(&asked).0
}

pub(super) fn summary(frame: &Value) -> String {
    format!(
        "status {} rules {} violations {} holds {}",
        frame["status"], frame["rules"], frame["violations"], frame["rule_holds"]
    )
}

pub(super) fn node(root: &Path, path: &str) -> Value {
    serde_json::from_slice(&fs::read(root.join(path)).unwrap()).unwrap()
}

pub(super) fn write(root: &Path, path: &str, value: &Value) {
    fs::write(root.join(path), value.to_string()).unwrap();
}

pub(super) fn repo(name: &str) -> super::tests::Scratch {
    fixture_repository(name, "U-two-parts")
}

pub(super) fn verdict<'a>(frame: &'a Value, rule: &str) -> &'a Value {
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
    let before = archkeel_eval::testing::rule_execution_counts();
    let frame = system(&root);
    let after = archkeel_eval::testing::rule_execution_counts();
    let declared = frame["self_test"]["contract"]["rules"].as_object().unwrap();
    assert!(declared.len() >= 2, "{}", summary(&frame));
    let mut ids: Vec<_> = declared.keys().cloned().collect();
    for source in ["a", "b"] {
        for rule in archkeel_contract::Rule::construct_defaults(source, "python", None) {
            ids.push(archkeel_contract::head_of(&rule).id().as_text().to_owned());
        }
    }
    let total = after.values().sum::<usize>() - before.values().sum::<usize>();
    assert_eq!(total, ids.len());
    for id in ids {
        let start = before.get(&id).copied().unwrap_or(0);
        assert_eq!(after[&id] - start, 1, "{id}");
    }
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

/// A `limit` rule at the root judges the files of every part: an oversized file of the second part is the FAIL.
#[test]
fn an_oversized_file_of_the_second_part_fails_the_limit_rule_by_its_path() {
    let root = repo("system-size");
    let mut shop = node(&root, ".archkeel.json");
    shop["rules"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id": "SIZE", "kind": "limit",
        "source": {"include": ["**/*.py"]}, "metric": "physical_lines", "unit": "file", "max": 5, "rationale": "Keep files short.",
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

/// The topology of a system run holds the module edges of EVERY part, judged by the facts of the part that wrote the
/// import: the edge of the second part to a module of the first part is there, and each resolved edge ends in a listed
/// module (the shell refuses a topology whose edge names no listed module).
#[test]
fn the_topology_of_a_system_holds_the_edges_of_every_part() {
    let root = repo("system-topology");
    let mut asked = super::tests::request(&root);
    asked["system"] = json!(true);
    asked["topology"] = json!(true);
    asked["config"] = json!("alpha/src/a/archkeel.toml");
    let frame = super::tests::frame(&asked).0;
    let topology = &frame["topology"];
    let modules: Vec<&str> = topology["modules"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["name"].as_str().unwrap())
        .collect();
    assert!(
        modules.contains(&"a.x") && modules.contains(&"b.y"),
        "{modules:?}"
    );
    for (name, part) in [("a.x", "alpha"), ("b.y", "beta")] {
        let row = topology["modules"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["name"] == name)
            .expect("module present");
        assert_eq!(row["part"], part, "{row}");
    }
    let edges = topology["edges"].as_array().unwrap();
    assert!(
        edges.iter().any(|edge| edge["source"] == "b.y"
            && edge["target"] == "a.x"
            && edge["resolution"] == "resolved"),
        "the edge of the second part is missing: {edges:?}"
    );
    for edge in edges.iter().filter(|edge| edge["resolution"] == "resolved") {
        let target = edge["target"].as_str().unwrap();
        assert!(
            modules.contains(&target) || !edge["target_file"].is_null(),
            "{edge}"
        );
    }
}

/// An end that is not resolved inside the system (an external package) is a row with its resolution, not a refusal of
/// the frame. The real Core publishes the system topology as one namespace (no `part` on rows): the join
/// that qualifies rows by part (`Topology::join`) has no production caller yet.
#[test]
fn an_external_end_in_a_system_frame_is_a_row_and_the_topology_stays() {
    let root = repo("system-topology-ends");
    let path = root.join("beta/src/b/y.py");
    let text = fs::read_to_string(&path).unwrap();
    fs::write(&path, format!("import not_a_known_package\n{text}")).unwrap();
    let mut asked = super::tests::request(&root);
    asked["system"] = json!(true);
    asked["topology"] = json!(true);
    asked["config"] = json!("alpha/src/a/archkeel.toml");
    let frame = super::tests::frame(&asked).0;
    let edges = frame["topology"]["edges"].as_array().unwrap();
    let open = edges
        .iter()
        .find(|edge| edge["target"] == "not_a_known_package")
        .expect("the external end is still a row");
    assert_ne!(open["resolution"], "resolved", "{open}");
    assert!(edges.iter().all(|edge| edge.get("part").is_none()));
    assert!(edges
        .iter()
        .any(|edge| edge["target"] == "a.x" && edge["resolution"] == "resolved"));
}

fn three_part_size_repo(name: &str) -> super::tests::Scratch {
    let root = repo(name);
    fs::create_dir_all(root.join("gamma/src/g")).unwrap();
    write(
        &root,
        "gamma/src/g/.archkeel.json",
        &json!({
            "schema": "archkeel-contract-6",
            "id": "gamma",
            "responsibilities": ["Own the gamma modules."],
            "modules": ["g.z"]
        }),
    );
    fs::write(
        root.join("gamma/src/g/archkeel.toml"),
        "[scan]\nlanguage = \"python\"\nroots = [\"gamma/src\"]\nnamespace = \"g\"\n",
    )
    .unwrap();
    fs::write(root.join("gamma/src/g/__init__.py"), "").unwrap();
    fs::write(root.join("gamma/src/g/z.py"), "def run():\n    return 3\n").unwrap();
    fs::write(root.join("alpha/src/a/bad.py"), [0xff_u8, 0xfe_u8, 0x00_u8]).unwrap();
    fs::write(root.join("gamma/src/g/large.py"), "# line\n".repeat(150)).unwrap();

    let mut shop = node(&root, ".archkeel.json");
    let rules = shop["rules"].as_array_mut().unwrap();
    for (id, include, limit) in [
        ("SIZE-LENIENT", "**/*.py", 50),
        ("SIZE-STRICT", "**/*.py", 1),
        ("SIZE-ALPHA", "alpha/**/*.py", 50),
        ("SIZE-100", "gamma/src/g/large.py", 100),
        ("SIZE-200", "gamma/src/g/large.py", 200),
    ] {
        rules.push(json!({
            "id": id,
            "kind": "limit",
            "source": {"include": [include]},
            "metric": "physical_lines", "unit": "file", "max": limit,
            "rationale": "Keep files short.",
            "provenance": ["docs/target.md"],
            "decided_by": "architect"
        }));
    }
    write(&root, ".archkeel.json", &shop);
    root
}

/// Deterministic counter proof on a 3-part system with 5 file-size rules (3 unique scopes) and
/// an unreadable (invalid UTF-8) file.
#[test]
fn a_three_part_system_run_loads_contract_parts_repo_and_file_sizes_once() {
    let root = three_part_size_repo("system-three-parts-counters");
    let (frame, deltas) = archkeel_runner::LanguagePrepared::with_prep_counts(|| {
        let before = (
            archkeel_contract::testing::parse_count(),
            crate::part::part_discovery_count(),
            crate::scan_contracts::root_contract_read_count(),
            archkeel_runner::LanguagePrepared::root_resolution_count(),
            archkeel_runner::LanguagePrepared::survey_count(),
            archkeel_runner::LanguagePrepared::git_head_count(),
            archkeel_runner::LanguagePrepared::git_dirty_count(),
            archkeel_runner::Scanned::file_size_listing_count(),
            archkeel_runner::Scanned::file_size_read_count(),
        );
        let frame = system(&root);
        let deltas = (
            archkeel_contract::testing::parse_count() - before.0,
            crate::part::part_discovery_count() - before.1,
            crate::scan_contracts::root_contract_read_count() - before.2,
            archkeel_runner::LanguagePrepared::root_resolution_count() - before.3,
            archkeel_runner::LanguagePrepared::survey_count() - before.4,
            archkeel_runner::LanguagePrepared::git_head_count() - before.5,
            archkeel_runner::LanguagePrepared::git_dirty_count() - before.6,
            archkeel_runner::Scanned::file_size_listing_count() - before.7,
            archkeel_runner::Scanned::file_size_read_count() - before.8,
        );
        (frame, deltas)
    });
    // 1 tree assembly, 1 part discovery, 1 root read, 1 root_of, 1 survey, 1 git head, 1 git dirty,
    // 3 unique `(include, exclude)` scopes across 5 rules & 3 parts.
    assert_eq!(
        (deltas.0, deltas.1, deltas.2, deltas.3, deltas.4, deltas.5, deltas.6, deltas.7),
        (1, 1, 1, 1, 1, 1, 1, 3)
    );
    let lenient = &frame["file_sizes"]["SIZE-LENIENT"];
    let unique_files = lenient["lines"].as_object().unwrap().len()
        + lenient["unreadable"].as_array().unwrap().len();
    assert_eq!(deltas.8, unique_files);
    let strict = &frame["file_sizes"]["SIZE-100"]["lines"];
    assert_eq!(strict["gamma/src/g/large.py"], 150);
    assert_eq!(strict, &frame["file_sizes"]["SIZE-200"]["lines"]);
    assert_eq!(verdict(&frame, "SIZE-100"), &json!("FAIL"));
    assert_eq!(verdict(&frame, "SIZE-200"), &json!("PASS"));
    for (id, max) in [("SIZE-LENIENT", 50), ("SIZE-STRICT", 1), ("SIZE-ALPHA", 50)] {
        assert_eq!(frame["file_sizes"][id]["max_lines"], max);
    }
    for rule_id in ["SIZE-LENIENT", "SIZE-STRICT", "SIZE-ALPHA"] {
        let unreadable = frame["file_sizes"][rule_id]["unreadable"]
            .as_array()
            .unwrap();
        assert!(
            unreadable.iter().any(|p| p == "alpha/src/a/bad.py"),
            "{rule_id}: {unreadable:?}"
        );
    }
    for (id, expected) in [
        ("SIZE-STRICT", "FAIL"),
        ("SIZE-LENIENT", "FAIL"),
        ("SIZE-ALPHA", "UNKNOWN"),
    ] {
        assert_eq!(verdict(&frame, id), &json!(expected));
    }
}
#[test]
fn a_broken_root_contract_refuses_system_with_human_readable_reason() {
    let root = repo("system-broken-root");
    fs::write(root.join(".archkeel.json"), "{not-valid-json").unwrap();
    let frame = system(&root);
    assert_eq!(frame["outcome"], "refused", "{frame}");
    let reason = frame["reason"].as_str().unwrap();
    assert!(reason.contains("directory contract"), "{reason}");
    assert!(!reason.contains("archkeel-core-refusal-1"), "{reason}");
    assert!(!reason.contains("{\"protocol\""), "{reason}");
}
