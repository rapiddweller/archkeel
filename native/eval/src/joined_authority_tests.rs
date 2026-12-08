// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! A rule that reads an authority that exists only per part answers UNKNOWN in a joined system, with the named cause,
//! and never decides from the weaker path that it falls back to. A rule that reads none is not touched.

use archkeel_model::{Graph, Model};
use serde_json::{json, Value};

use crate::join_tests::{part, Cross};
use crate::rule_kind_tests::rule;
use crate::tests::contract;

const JOINED: &str = "authority exists only per part, not joined";

/// The word and the holds of rule `R` over the joined graph of the parts `data` and `domain`, with the contract rules
/// `rules` and the change `change` of the contract.
fn joined(rules: &[Value], change: fn(&mut Value)) -> (String, Vec<String>) {
    let rules = rules.to_vec();
    let contract = contract(|value| {
        // The newest flat grammar states every kind of rule.
        value["schema_version"] = json!("3.26.0");
        value["rules"] = json!(rules);
        change(value);
    })
    .expect("the contract loads");
    let graph = Graph::join(vec![
        part("src/data", Cross::External),
        part("src/domain", Cross::Holds),
    ])
    .expect("the parts join");
    let model = Model::of(&contract, graph, None)
        .map_err(|refused| refused.1)
        .expect("the model");
    let outcomes = crate::evaluate(&model, None);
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
    (crate::tree_tests::verdict(&outcomes, "R").0, holds)
}

fn keep(_: &mut Value) {}

fn one(kind: &str, fields: Value) -> Vec<Value> {
    vec![rule("R", kind, fields)]
}

fn named(holds: &[String], authority: &str) -> bool {
    holds
        .iter()
        .any(|hold| hold.contains(&format!("{JOINED}: {authority}")))
}

#[test]
fn each_kind_that_reads_an_authority_is_unknown_with_the_named_cause() {
    let forbid = json!({"source": "shop.src.domain", "target": "shop.src.data", "include_type_checking": true});
    let cases = [
        ("complete_requires", json!({}), "profile limits"),
        ("complete_requires", json!({}), "written doors"),
        ("interface_boundary", json!({}), "profile limits"),
        ("interface_boundary", json!({}), "written doors"),
        (
            "forbidden_construct",
            json!({"source": "shop", "constructs": ["string_literal_compare"]}),
            "construct evidence",
        ),
        (
            "forbidden_construct",
            json!({"source": "shop", "constructs": ["string_literal_compare"]}),
            "profile limits",
        ),
        ("forbidden_dependency", forbid, "profile limits"),
        ("unused_public", json!({"source": "shop"}), "public items"),
    ];
    let mut failures = Vec::new();
    for (kind, fields, authority) in cases {
        let (word, holds) = joined(&one(kind, fields), keep);
        // `written doors` is read only by a profile that requires them: the TypeScript profile does not. The construct
        // evidence of parts of one profile is united, so a joined run that measured it is not held for it.
        let expected = !matches!(authority, "written doors" | "construct evidence");
        if word != "UNKNOWN" && expected || named(&holds, authority) != expected {
            failures.push(format!("{kind}/{authority}: {word} {holds:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_proven_violation_in_the_evidence_stays_fail_beside_the_hold() {
    // `data` imports `domain`: across the two parts this is an edge that neither part saw alone.
    let forbid = json!({"source": "shop.src.data", "target": "shop.src.domain", "include_type_checking": true});
    let (word, holds) = joined(&one("forbidden_dependency", forbid), keep);
    assert_eq!(word, "FAIL", "{holds:?}");
    assert!(named(&holds, "profile limits"), "{holds:?}");
}

#[test]
fn a_kind_that_reads_no_authority_is_not_touched() {
    let cases = [
        one("no_component_cycles", json!({})),
        one(
            "file_size",
            json!({"source": {"include": ["src/**"]}, "max_lines": 500}),
        ),
        one("complete_assignment", json!({"source": "shop.src.data"})),
        one(
            "sibling_isolation",
            json!({"members": ["shop.src.data.local_x2e_ts", "shop.src.data.remote_x2e_ts"]}),
        ),
        one(
            "external_dependency_scope",
            json!({"dependency": "@shop/transport", "allowed_sources": ["shop.src.data"]}),
        ),
    ];
    for rules in cases {
        let (word, holds) = joined(&rules, keep);
        assert!(
            !holds.iter().any(|hold| hold.contains(JOINED)),
            "{word} {holds:?}"
        );
    }
}
