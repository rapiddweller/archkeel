// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! A rule never reads PASS on evidence that lacks a component of the contract (review of S2, #2495 for every kind).
//! Each case runs the rule ALONE: no always-failing rule beside it, so the run is not UNKNOWN for another reason.
//! The scan roots are narrowed to `src/domain`, so the directories of `data` and `presentation` lie outside the
//! evidence.

use serde_json::{json, Value};

use crate::directory_tree_tests::{authorized, model_changed, model_set};
use crate::rule_kind_tests::{rule, sized, with_layers};

const OUTSIDE: &str = "outside the scan roots";

/// The word of the rule `R` and the texts of all its holds.
fn judge(kind: &str, fields: &Value, root: &str) -> (String, Vec<String>) {
    // `complete_external_scope` reads the declarations of the contract: the declaring rule sits beside it.
    let mut rules = vec![rule("R", kind, fields.clone())];
    if kind == "complete_external_scope" {
        let scope = json!({"dependency": "@shop/transport", "allowed_sources": ["shop.src.data"]});
        rules.push(rule("SCOPE", "external_dependency_scope", scope));
    }
    let mut nodes = authorized();
    nodes[0].1["rules"] = json!(rules);
    if kind == "layer_order" {
        with_layers(&mut nodes);
    }
    let model = model_changed(&nodes, root, |_| {});
    let outcomes = crate::evaluate(&model, None);
    let (word, _) = crate::tree_tests::verdict(&outcomes, "R");
    let holds = crate::tree_tests::find(&outcomes, "R")
        .map(|outcome| {
            outcome
                .result()
                .holds()
                .iter()
                .map(ToString::to_string)
                .collect()
        })
        .unwrap_or_default();
    (word, holds)
}

/// One kind, with the evidence under test. `inside` is the root that keeps the rule's OWN subjects in the evidence
/// and puts the other components outside it: the rule would reach `baseline` there if coverage did not decide.
struct Case {
    kind: &'static str,
    fields: Value,
    inside: &'static str,
    baseline: &'static str,
}

/// Kinds whose coverage check is PROVED (an exact kind reads only the components that its rule selects, so its
/// `inside` roots leave the selected component `data` outside; the other components are irrelevant to it): with the roots at `full` the rule is `baseline`, with the roots at `inside`
/// every subject of the rule is in the evidence and nothing but coverage can make the rule UNKNOWN.
fn proved() -> Vec<Case> {
    let local = "shop.src.data.local_x2e_ts";
    let remote = "shop.src.data.remote_x2e_ts";
    let case = |kind, fields, inside, baseline| Case {
        kind,
        fields,
        inside,
        baseline,
    };
    vec![
        case("complete_requires", json!({}), "src/domain", "PASS"),
        case("no_component_cycles", json!({}), "src/domain", "PASS"),
        case(
            "complete_assignment",
            json!({"source": "shop.src.data"}),
            "src/domain",
            "PASS",
        ),
        case(
            "root_layout",
            json!({"root": "shop.src.data", "allowed_children": [local, remote]}),
            "src/domain",
            "PASS",
        ),
        case(
            "external_dependency_scope",
            json!({"dependency": "@shop/transport", "allowed_sources": ["shop.src.data"]}),
            "src/data,src/domain",
            "PASS",
        ),
        case(
            "complete_external_scope",
            json!({"source": "shop.src.data"}),
            "src/domain",
            "PASS",
        ),
        case(
            "sibling_isolation",
            json!({"members": [local, remote]}),
            "src/domain",
            "PASS",
        ),
        case(
            "forbidden_dependency",
            json!({"source": local, "target": remote, "include_type_checking": true}),
            "src/domain",
            "PASS",
        ),
        case(
            "layer_order",
            json!({"layers": ["Core", "Adapters", "Edge"]}),
            "src/data,src/domain",
            "PASS",
        ),
    ]
}

/// Kinds whose coverage check is NOT proved here: the rule is UNKNOWN for another reason even with full coverage
/// (the TypeScript reply cannot state the evidence). The coverage hold is present, but nothing shows that the check
/// alone decides. The next Eval PR builds their fixtures with a language that supports them.
fn masked() -> Vec<(&'static str, Value, &'static str)> {
    vec![
        (
            "interface_boundary",
            json!({}),
            "the TypeScript reply gives no publication surface",
        ),
        (
            "forbidden_construct",
            json!({"source": "shop", "constructs": ["string_literal_compare"]}),
            "construct absence is not completely observed by this adapter",
        ),
        (
            "unused_public",
            json!({"source": "shop"}),
            "the collector does not state every public symbol",
        ),
    ]
}

/// Two fixtures of one kind: the rule reaches `baseline` at the full roots, and UNKNOWN with the coverage hold at the
/// roots that keep only its own subjects.
#[test]
fn coverage_is_proved_for_the_kinds_that_otherwise_reach_their_verdict() {
    let mut failures = Vec::new();
    for case in proved() {
        let (baseline, _) = judge(case.kind, &case.fields, "src");
        let (word, holds) = judge(case.kind, &case.fields, case.inside);
        let named = holds.iter().any(|hold| hold.contains(OUTSIDE));
        if baseline != case.baseline || word != "UNKNOWN" || !named {
            failures.push(format!(
                "{}: full roots {baseline} (want {}), roots {}: {word}, coverage hold named: {named}",
                case.kind, case.baseline, case.inside
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Coverage NOT proved: each of these kinds is UNKNOWN at the full roots too, for the reason named. The test only
/// checks that the coverage hold is listed beside it and that the kind never reads PASS.
#[test]
fn coverage_is_not_proved_for_the_masked_kinds_but_never_reads_pass() {
    for (kind, fields, why) in masked() {
        let (full, _) = judge(kind, &fields, "src");
        assert_eq!(full, "UNKNOWN", "{kind}: masked by {why}");
        let (word, holds) = judge(kind, &fields, "src/domain");
        assert_eq!(word, "UNKNOWN", "{kind}");
        assert!(
            holds.iter().any(|hold| hold.contains(OUTSIDE)),
            "{kind}: {holds:?}"
        );
    }
}

/// `limit` is judged on the Git listing of its own globs, which the Core measures for the repository: it does
/// not read the scan roots, so the roots change nothing. This is a written decision, not an omission.
#[test]
fn limit_needs_no_scan_coverage_and_its_verdict_does_not_depend_on_the_roots() {
    let rules = json!([rule(
        "R",
        "limit",
        json!({"source": {"include": ["src/**"]}, "metric": "physical_lines", "unit": "file", "max": 500})
    )]);
    let mut nodes = authorized();
    nodes[0].1["rules"] = rules;
    for root in ["src", "src/domain"] {
        let model = model_set(&nodes, root, |_| {}, sized(10, None));
        let outcomes = crate::evaluate(&model, None);
        assert_eq!(
            crate::tree_tests::verdict(&outcomes, "R").0,
            "PASS",
            "{root}"
        );
    }
}

/// A proven violation inside the evidence that exists stays FAIL (FAIL beats UNKNOWN), and the coverage hold stays
/// visible beside it.
#[test]
fn a_proven_violation_stays_fail_and_the_missing_coverage_stays_visible() {
    let fields =
        json!({"source": "shop.src.domain", "target": "shop.src", "include_type_checking": true});
    let (word, holds) = judge("forbidden_dependency", &fields, "src/domain");
    assert_eq!(word, "FAIL", "{holds:?}");
    assert!(holds.iter().any(|hold| hold.contains(OUTSIDE)), "{holds:?}");
}
