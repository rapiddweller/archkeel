// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The dependency scope proof of `complete_requires` (AD-418).
//!
//! The host can accept a coverage gap of a `complete_requires` rule when the receipt carries its
//! dependency scope proof (`ir/decisions.py` `_scoped_dependency_receipt`). It accepts the proof
//! only from a reply whose runtime can carry it (`_native_scope_runtime_valid`). The core cannot
//! replay it. A coverage gap gives an UNKNOWN row; a kept pair gap stays a named part.

use archkeel_model::{Cause, Incomplete, Part, Reason, Settings, Unsupported};
use serde_json::{json, Value};

use crate::direction_tests::{both, unchanged, MAIN};
use crate::gap_scope_tests::{failed, gap, rooted, run, word, Run, INDEX, LOCAL, ORDER, PAGE};

/// The reply as the reply of the runtime that can carry the proof.
fn proving(reply: &mut Value) {
    reply["facts"]["runtime"]["name"] = json!("python");
}

fn requires(found: &Run) -> (String, Option<Reason>) {
    found
        .0
        .get("REQUIRES")
        .cloned()
        .unwrap_or_else(|| ("no verdict".to_owned(), None))
}

fn kept(found: &Run, count: usize) -> bool {
    let (word, why) = requires(found);
    word == "UNKNOWN"
        && matches!(why, Some(Reason::NotComplete(Cause::PairGaps(held))) if held.count() == count)
}

fn part() -> Option<Reason> {
    Some(Reason::Unsupported(Unsupported::ScopeProof(
        Part::ScopedRequires,
    )))
}

/// A gap that names no source module: no contract can drop it.
fn coverage_gap(reply: &mut Value) {
    let gap = json!({
        "id": "UNKNOWN-00000000000000cc", "evidence_class": "UNKNOWN", "area": "source",
        "kind": "collection_gap", "title": "gap", "subjects": [LOCAL],
        "evidence_ids": [], "fact_ids": [], "rule_ids": [], "provenance": [],
        "data": {"reason": "gap", "module": LOCAL}
    });
    reply["facts"]["sections"][1]["records"] = json!([gap.clone()]);
    reply["facts"]["coverage"]["gaps"] = json!([gap]);
    reply["facts"]["coverage"]["full_scope"] = json!(false);
}

#[test]
fn a_kept_gap_of_a_runtime_without_the_proof_is_a_fact_for_complete_requires() {
    // Out of scope of the proof: the host never accepts it from this runtime.
    let found = run(unchanged, gap(PAGE, MAIN.0), rooted()).unwrap_or_else(failed);
    assert!(kept(&found, 1), "{:?}", requires(&found));
}

#[test]
fn a_pair_within_one_component_does_not_hold_the_requires_receipt() {
    let found = run(unchanged, gap(INDEX, ORDER), rooted()).unwrap_or_else(failed);
    assert_eq!(requires(&found), ("PASS".to_owned(), None));
    assert!(found.1.is_err(), "the run still has a pair gap");
}

#[test]
fn an_unrestricted_declared_target_does_not_resolve_a_missing_name() {
    let found = run(unchanged, gap(PAGE, INDEX), rooted()).unwrap_or_else(failed);
    assert!(kept(&found, 1));
}

#[test]
fn a_module_port_covers_a_known_edge_but_does_not_prove_a_missing_name() {
    // The flat package port `shop.src.domain` is retired with flat packages: a v6 grant names modules.
    for port in [INDEX] {
        let contract = |value: &mut Vec<(&'static str, Value)>| {
            value[3].1["requires"][0]["modules"] = json!([port]);
        };
        let possible = run(contract, gap(PAGE, INDEX), rooted()).unwrap_or_else(failed);
        let known = run(contract, unchanged, rooted()).unwrap_or_else(failed);
        assert!(kept(&possible, 1), "{port}: {:?}", requires(&possible));
        assert_eq!(requires(&known), ("PASS".to_owned(), None), "{port}");
        assert!(possible.1.is_err());
    }
    // A grant of a module that no reply knows, or of a symbol, is retired with the flat `through` names.
    for port in [ORDER.to_owned()] {
        let contract = |value: &mut Vec<(&'static str, Value)>| {
            value[3].1["requires"][0]["modules"] = json!([INDEX, port]);
        };
        let possible = run(contract, gap(PAGE, ORDER), rooted()).unwrap_or_else(failed);
        assert!(kept(&possible, 1), "{port}: {:?}", requires(&possible));
    }
    let contract = |value: &mut Vec<(&'static str, Value)>| {
        value[3].1["requires"][0]["modules"] =
            json!([archkeel_contract::testing::REPO, INDEX, ORDER]);
    };
    for (source, target) in [
        (PAGE, "shop.src.domain.unseen"),
        ("shop.src.presentation.unseen", INDEX),
    ] {
        let possible = run(contract, gap(source, target), rooted()).unwrap_or_else(failed);
        assert!(kept(&possible, 1), "{source} -> {target}");
    }
}

#[test]
fn a_through_port_and_an_unseen_target_keep_the_receipt_open() {
    let restricted = |contract: &mut Vec<(&'static str, Value)>| {
        contract[3].1["requires"][0]["modules"] = json!([INDEX]);
    };
    let found = run(restricted, gap(PAGE, ORDER), rooted()).unwrap_or_else(failed);
    assert!(kept(&found, 1), "{:?}", requires(&found));
    let unseen = run(unchanged, gap(PAGE, "shop.unseen"), rooted()).unwrap_or_else(failed);
    assert!(kept(&unseen, 1), "{:?}", requires(&unseen));
}

#[test]
fn an_ambiguous_owner_cannot_release_a_pair() {
    let overlap = |contract: &mut Vec<(&'static str, Value)>| {
        // The root claims `INDEX` too: the module has two owners.
        contract[0].1["modules"] = json!([INDEX, MAIN.0]);
    };
    let found = run(overlap, gap(INDEX, ORDER), rooted()).unwrap_or_else(failed);
    assert_eq!(word(&found, "REQUIRES"), "UNKNOWN");
}

#[test]
fn an_observed_undeclared_crossing_fails_even_with_an_allowed_pair_gap() {
    let found = run(
        unchanged,
        both(
            crate::direction_tests::point(7, MAIN.0, MAIN.1, false),
            gap(INDEX, ORDER),
        ),
        rooted(),
    )
    .unwrap_or_else(failed);
    assert_eq!(word(&found, "REQUIRES"), "FAIL");
}

#[test]
fn incomplete_publication_and_undecided_permission_both_hold_requires() {
    let reply = crate::tests::reply_or_refusal(|reply| {
        for row in crate::direction_tests::records(reply) {
            let source = row["data"]["source_module"].as_str().unwrap();
            if source == PAGE {
                row["kind"] = json!("selected_impl");
            } else if source != LOCAL {
                continue;
            }
            row["data"]["reexport_chain"] = json!([]);
        }
    })
    .expect("both unresolved crossings bind to observed modules");
    for violation in [false, true] {
        let contract = crate::tests::contract(|contract| {
            if violation {
                contract[3].1["modules"] = json!(["shop.src.presentation.none"]);
            }
        })
        .expect("complete contract");
        let model =
            archkeel_model::Model::derive(&contract, &reply, crate::tests::unrooted_settings())
                .unwrap();
        let outcomes = crate::evaluate(&model, None);
        let requires = outcomes
            .iter()
            .find(|row| row.rule() == "REQUIRES")
            .unwrap();
        let holds = requires.result().holds();
        assert!(holds.contains(&Cause::published_impl().into()), "{holds:?}");
        assert!(holds.contains(&Cause::Undecided(1).into()), "{holds:?}");
        assert!(holds.contains(&Part::ScanRoots.into()), "{holds:?}");
        assert_eq!(requires.violations().len(), usize::from(violation));
        assert_eq!(
            requires.result().conformity(),
            if violation {
                crate::Conformity::Fail
            } else {
                crate::Conformity::Unknown
            },
        );
    }
}

#[test]
fn a_kept_gap_of_the_runtime_with_the_proof_stays_a_named_part() {
    // In scope of the proof: the host can accept the gap, the core cannot replay the proof.
    let found = run(unchanged, both(proving, gap(PAGE, MAIN.0)), rooted()).unwrap_or_else(failed);
    assert_eq!(requires(&found), ("UNKNOWN".to_owned(), part()));
    let contract = crate::tests::contract(unchanged).unwrap();
    let reply = crate::tests::reply(both(proving, gap(PAGE, MAIN.0))).unwrap();
    let model = archkeel_model::Model::derive(&contract, &reply, rooted()).unwrap();
    let outcomes = crate::evaluate(&model, None);
    let result = outcomes
        .iter()
        .find(|row| row.rule() == "REQUIRES")
        .unwrap()
        .result();
    assert!(result
        .holds()
        .iter()
        .any(|reason| matches!(reason, Reason::NotComplete(Cause::PairGaps(_)))));
    // The same facts without the gap: the verdict of the host.
    let clean = run(unchanged, proving, rooted()).unwrap_or_else(failed);
    assert_eq!(requires(&clean), ("PASS".to_owned(), None));
}

#[test]
fn a_coverage_gap_follows_the_runtime_too() {
    let found = run(unchanged, coverage_gap, rooted()).unwrap_or_else(failed);
    let fact = Some(Reason::Incomplete(Incomplete::CoverageGaps {
        whole: 1,
        reported: 1,
    }));
    assert_eq!(requires(&found), ("UNKNOWN".to_owned(), fact));
    let proved = run(unchanged, both(proving, coverage_gap), rooted()).unwrap_or_else(failed);
    let (status, reason) = requires(&proved);
    assert_eq!(status, "UNKNOWN");
    assert_eq!(
        reason.map(|value| value.to_string()).as_deref(),
        Some("incomplete scope: the core cannot prove the dependency scope with a coverage gap")
    );
}

#[test]
fn a_kept_gap_without_the_scan_roots_comes_before_the_missing_receipt() {
    // No roots: the receipt of the rule is missing (`Part::ScanRoots`). The gap is a fact for
    // this runtime, and a fact comes before a part.
    let unrooted: Settings = crate::tests::unrooted_settings();
    let found = run(unchanged, gap(PAGE, MAIN.0), unrooted.clone()).unwrap_or_else(failed);
    assert!(kept(&found, 1), "{:?}", requires(&found));
    let clean = run(unchanged, unchanged, unrooted).unwrap_or_else(failed);
    let missing = Some(Reason::Unsupported(Unsupported::ScopeProof(
        Part::ScanRoots,
    )));
    assert_eq!(requires(&clean), ("UNKNOWN".to_owned(), missing));
    // Without roots no rule states its coverage: the assignment rule is UNKNOWN too, never PASS.
    assert_eq!(word(&clean, "ASSIGNMENT"), "UNKNOWN");
}
