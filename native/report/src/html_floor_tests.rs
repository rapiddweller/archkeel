// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// The Explorer does not derive verdicts for components, cells or edges.

use super::*;

#[test]
fn a_misplaced_class_belongs_to_its_defining_module_and_cites_only_its_evidence() {
    let mut frame = frame_of(
        Some("FAIL"),
        json!({"LAYOUT": ["symbol_placement", "FAIL"]}),
    );
    frame["topology"]["modules"][0]["path"] = json!("src/client.py");
    frame["details"] = json!({"LAYOUT": [{"source": "m0.Client", "target": "m0",
        "cause": "class outside allowed modules", "misplaced_class_fact": "SYM-1", "evidence": ["E1"]}]});
    frame["locations"] = json!({"E1": {"path": "src/client.py", "line": 7},
        "E2": {"path": "Cargo.toml", "line": 3}});
    let page = document(&frame);
    let data = payload(&page);
    let atlas = &data["atlas"];
    let finding = &atlas["findings"][0];
    assert_eq!(finding["title"], "Misplaced class: m0.Client");
    assert_eq!(finding["line"], 7);
    let owner = atlas["components"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "COMP-0")
        .unwrap();
    assert!(owner.get("status").is_none());
    let block = page
        .split("id=\"x1\"")
        .nth(1)
        .unwrap()
        .split("</article>")
        .next()
        .unwrap();
    assert!(block.contains("m0</span>") && block.contains("src/client.py:7"));
    assert!(!block.contains("IMPORTS") && !block.contains("Cargo.toml"));
    frame["locations"] = json!({});
    assert!(document(&frame).contains("No source location recorded"));
}

fn no_local_verdicts(data: &Value) {
    let atlas = &data["atlas"];
    assert!(atlas["components"]
        .as_array()
        .unwrap()
        .iter()
        .all(|c| c.get("status").is_none()));
    assert!(atlas["cells"]
        .as_array()
        .unwrap()
        .iter()
        .all(|c| c[3].is_null()));
    for level in atlas["levels"].as_array().unwrap() {
        assert!(level["edges"]
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e.get("status").is_none()));
    }
}

/// A frame of three components and two imports between them, with this status and these rules.
fn frame_of(status: Option<&str>, rules: Value) -> Value {
    let mut frame = json!({"rules": rules, "topology": components(3, &[(0, 1), (1, 2)]),
        "scope": "incomplete scope: the collector does not state every public symbol"});
    if let Some(status) = status {
        frame["status"] = json!(status);
    }
    frame
}

// #1451: the rule is UNKNOWN for the whole run, and no gap or held pair names a module. Before
// AD-730 every box and every cell showed PASS: a false PASS on the page.
#[test]
fn a_run_that_is_unknown_for_a_reason_of_the_whole_run_shows_no_pass() {
    let unknown_rule =
        json!({"R-USED": ["unused_public", "UNKNOWN"], "R-DEP": ["forbidden_dependency", "PASS"]});
    let cases = [
        (
            "unknown rule",
            frame_of(Some("UNKNOWN"), unknown_rule.clone()),
        ),
        ("open scope", frame_of(Some("UNKNOWN"), json!({}))),
        ("fail beside an unknown rule", {
            let mut rules = unknown_rule.clone();
            rules["R-CYCLE"] = json!(["no_component_cycles", "FAIL"]);
            frame_of(Some("FAIL"), rules)
        }),
        ("no status", frame_of(None, unknown_rule)),
    ];
    for (name, frame) in cases {
        let data = payload(&document(&frame));
        assert!(
            !data["atlas"]["components"].as_array().unwrap().is_empty(),
            "{name}"
        );
        no_local_verdicts(&data);
    }
}

// AD-730: the floor holds only an open run. A decided run keeps PASS where nothing fails.
#[test]
fn a_decided_run_does_not_assign_local_verdicts() {
    let pass = frame_of(
        Some("PASS"),
        json!({"R-DEP": ["forbidden_dependency", "PASS"]}),
    );
    no_local_verdicts(&payload(&document(&pass)));
    no_local_verdicts(&payload(&document(&decided_fail())));
}

/// A FAIL frame of one violated import that proves each rule of the contract decided, as the
/// core writes it: the scope is `complete` and `unsupported.rules` is an empty list.
fn decided_fail() -> Value {
    let mut frame = dependency_frame(1);
    frame["scope"] = json!("complete");
    frame["unsupported"] = json!({"rules": {}, "sections": {}, "report": null});
    frame
}

// #1507: a FAIL run beside an unported rule. The unported rule has no row (it sits in
// `unsupported.rules`) and may break inside any box, so no box shows PASS. The same holds for an
// open scope, a frame without the list, one reason for the whole contract, and a rule that
// `explain` names without a row.
#[test]
fn a_fail_beside_a_rule_without_a_row_shows_no_pass_box() {
    let unported = json!({"PROTOCOLS-IN-SERVICE":
        "unsupported: rule kind SymbolPlacement: the slice of its family ports it"});
    let mut cases = Vec::new();
    let mut frame = decided_fail();
    frame["unsupported"]["rules"] = unported;
    cases.push(("unported rule", frame));
    let mut frame = decided_fail();
    frame["scope"] = json!("incomplete scope: the profile cannot decide a budget");
    cases.push(("open scope", frame));
    let mut frame = decided_fail();
    frame.as_object_mut().unwrap().remove("unsupported");
    cases.push(("no list", frame));
    let mut frame = decided_fail();
    frame["unsupported"]["rules"] = json!("contract <refused>");
    cases.push(("whole contract", frame));
    let mut frame = decided_fail();
    frame["explain"]["rules"]["PLACE"] = json!({"kind": "symbol_placement"});
    cases.push(("unshaped rule", frame));
    for (name, frame) in cases {
        no_local_verdicts(&payload(&document(&frame)));
        let page = document(&frame);
        assert!(page.contains("<h1>Verdict: FAIL</h1>"), "{name}");
    }
    // The title does not say "0 unknown" alone: the unported rule is not decided either.
    let mut frame = decided_fail();
    frame["unsupported"]["rules"] = json!({"PLACE": "unsupported: rule kind"});
    let page = document(&frame);
    assert!(
        page.contains("1 rule violated in 1 place, 0 unknown, 1 gap with no rule"),
        "{page}"
    );
    assert!(document(&decided_fail()).contains("1 rule violated in 1 place, 0 unknown<"));
}

// AD-730: a frame without a status still names its cause and a next step.
#[test]
fn a_frame_without_a_status_names_its_cause_and_a_next_step() {
    let page = document(&json!({"rules": {}, "scope": "missing input: no valid collector reply"}));
    assert!(page.contains("<h1>Verdict: unavailable</h1>"));
    assert!(page.contains("missing input: no valid collector reply"));
    assert!(page.contains("archkeel validate --verbose"));
    let bare = document(&json!({}));
    assert!(bare.contains("The frame states no status"), "{bare}");
    assert!(bare.contains("archkeel validate --verbose"));
}
