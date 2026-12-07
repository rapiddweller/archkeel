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
    let mut nodes = authorized();
    nodes[0].1["rules"] = json!([rule("R", kind, fields.clone())]);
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

/// Every kind that ranges over the model. `file_size` is the one that needs no scan coverage (below).
fn kinds() -> Vec<(&'static str, Value)> {
    vec![
        ("complete_requires", json!({})),
        ("complete_assignment", json!({"source": "shop"})),
        (
            "root_layout",
            json!({"root": "shop.src", "allowed_children": ["shop.src.domain", "shop.src.data", "shop.src.presentation", "shop.src.main_x2e_ts"]}),
        ),
        ("complete_external_scope", json!({"source": "shop"})),
        (
            "external_dependency_scope",
            json!({"dependency": "@shop/transport", "allowed_sources": ["shop.src.data"]}),
        ),
        ("no_component_cycles", json!({})),
        ("interface_boundary", json!({})),
        (
            "sibling_isolation",
            json!({"members": ["shop.src.data.local_x2e_ts", "shop.src.data.remote_x2e_ts"]}),
        ),
        (
            "forbidden_dependency",
            json!({"source": "shop.src.domain", "target": "shop.src.data", "include_type_checking": true}),
        ),
        (
            "layer_order",
            json!({"layers": ["Core", "Adapters", "Edge"]}),
        ),
        (
            "forbidden_construct",
            json!({"source": "shop", "constructs": ["string_literal_compare"]}),
        ),
        ("unused_public", json!({"source": "shop"})),
    ]
}

#[test]
fn no_rule_kind_reads_pass_when_a_component_lies_outside_the_evidence() {
    let mut failures = Vec::new();
    for (kind, fields) in kinds() {
        let (word, holds) = judge(kind, &fields, "src/domain");
        let named = holds.iter().any(|hold| hold.contains(OUTSIDE));
        if word != "UNKNOWN" || !named {
            failures.push(format!("{kind}: {word}, coverage hold named: {named}"));
        }
    }
    assert!(
        failures.is_empty(),
        "UNKNOWN with the coverage hold is required:\n{}",
        failures.join("\n")
    );
}

/// `file_size` is judged on the Git listing of its own globs, which the Core measures for the repository: it does
/// not read the scan roots, so the roots change nothing. This is a written decision, not an omission.
#[test]
fn file_size_needs_no_scan_coverage_and_its_verdict_does_not_depend_on_the_roots() {
    let rules = json!([rule(
        "R",
        "file_size",
        json!({"source": {"include": ["src/**"]}, "max_lines": 500})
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

/// With every component inside the roots the same rules keep their verdicts: the precondition removes no PASS
/// that the evidence supports.
#[test]
fn full_coverage_keeps_the_verdicts() {
    for (kind, expected) in [
        ("complete_requires", "PASS"),
        ("complete_assignment", "PASS"),
        ("root_layout", "PASS"),
        ("no_component_cycles", "PASS"),
        ("layer_order", "PASS"),
    ] {
        let fields = kinds()
            .into_iter()
            .find(|(name, _)| *name == kind)
            .map(|(_, f)| f)
            .unwrap_or_default();
        assert_eq!(judge(kind, &fields, "src").0, expected, "{kind}");
    }
}
