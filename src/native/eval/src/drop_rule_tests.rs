// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The drop rule of the pair gaps (slice S7, AD-384 point 4, review B1 and S1 of #1084).
//!
//! The host drops an allowed pair gap only for a profile whose host drops it
//! (`check/pair_gaps.py:66`); the model reads that from the typed profile fact
//! (`PairGapDrop`). A gap that it keeps holds the rules that it can change; so does a gap that
//! it drops (AD-418, `dropped_gap_tests.rs`). The H-typescript reply keeps every gap; the
//! `dropping` form of the same reply is a reply of a profile whose host drops.

use serde_json::{json, Value};

use crate::direction_tests::{both, unchanged, MAIN};
use crate::gap_scope_tests::{
    dropping, dropping_settings, failed, gap, held, rooted, run, run_held, word, Run, INDEX, ORDER,
    PAGE,
};

/// Each rule passes and the run is complete: the dropped gap changes no reading.
fn all_pass(found: &Run) -> bool {
    !found.0.is_empty()
        && found
            .0
            .values()
            .all(|(word, why)| word == "PASS" && why.is_none())
        && found.1 == Ok(())
}

fn texts(gaps: &[String]) -> Vec<&str> {
    gaps.iter().map(String::as_str).collect()
}

/// The H-typescript contract without the two rules that name modules.
#[expect(
    clippy::ptr_arg,
    reason = "one closure type with the other changes in `both`"
)]
fn unnamed(contract: &mut Vec<(&'static str, Value)>) {
    if let Some(rules) = contract[0].1["rules"].as_array_mut() {
        rules.retain(|rule| rule["id"] != "DOMAIN-NO-DATA" && rule["id"] != "DATA-PEERS");
    }
}

fn without(id: &'static str) -> impl FnOnce(&mut Vec<(&'static str, Value)>) + Clone {
    move |contract: &mut Vec<(&'static str, Value)>| {
        if let Some(rules) = contract[0].1["rules"].as_array_mut() {
            rules.retain(|rule| rule["id"] != id);
        }
    }
}

#[test]
fn a_planted_allowed_gap_on_a_profile_whose_host_keeps_it_holds_its_readings_and_the_run() {
    // Review B1: Python keeps this gap for this profile and gives UNKNOWN on each rule.
    // The gap holds the run, but the target has no return path at either level.
    let shown = [format!("{} -> {PAGE}", MAIN.0)];
    let found = run(unchanged, gap(MAIN.0, PAGE), rooted()).unwrap_or_else(failed);
    assert_eq!(word(&found, "REQUIRES"), "UNKNOWN");
    assert!(run_held(&found, &texts(&shown)));
    for rule in [
        "COMPONENT-CYCLES",
        "MODULE-CYCLES",
        "LAYOUT",
        "ASSIGNMENT",
        "EXTERNAL-SHOP",
        "DOMAIN-NO-DATA",
        "DATA-PEERS",
    ] {
        assert_eq!(word(&found, rule), "PASS", "{rule}");
    }
}

#[test]
fn a_gap_that_the_drop_rule_drops_can_hide_a_private_name() {
    let found = run(
        unchanged,
        both(dropping, gap(MAIN.0, PAGE)),
        dropping_settings(),
    )
    .unwrap_or_else(failed);
    assert_eq!(word(&found, "REQUIRES"), "UNKNOWN");
    assert!(found.1.is_err(), "{found:?}");
    let clean = run(unchanged, dropping, dropping_settings()).unwrap_or_else(failed);
    assert!(all_pass(&clean), "{:?}", clean.0);
}

#[test]
fn a_gap_along_a_requires_with_through_is_kept() {
    // Review S1 (a): app requires presentation only through `page`; the drop rule keeps the gap.
    let through = |contract: &mut Vec<(&'static str, Value)>| {
        // The grants of the shop carry modules: the root already reaches `presentation` through `PAGE`.
        contract[0].1["requires"][1]["modules"] = json!([PAGE]);
    };
    let shown = [format!("{} -> {PAGE}", MAIN.0)];
    let found = run(
        through,
        both(dropping, gap(MAIN.0, PAGE)),
        dropping_settings(),
    )
    .unwrap_or_else(failed);
    assert!(run_held(&found, &texts(&shown)), "{:?}", found.1);
    assert_eq!(word(&found, "COMPONENT-CYCLES"), "PASS");
}

#[test]
fn a_gap_that_a_rule_names_is_kept() {
    // Review S1 (d): DOMAIN-NO-DATA names `shop.src.presentation`, an end of the gap.
    let named = |contract: &mut Vec<(&'static str, Value)>| {
        if let Some(rules) = contract[0].1["rules"].as_array_mut() {
            for rule in rules
                .iter_mut()
                .filter(|rule| rule["id"] == "DOMAIN-NO-DATA")
            {
                rule["target"] = json!("shop.src.presentation");
            }
        }
    };
    let shown = [format!("{} -> {PAGE}", MAIN.0)];
    let found = run(
        named,
        both(dropping, gap(MAIN.0, PAGE)),
        dropping_settings(),
    )
    .unwrap_or_else(failed);
    assert!(run_held(&found, &texts(&shown)), "{:?}", found.1);
    // The rule reads the edges from domain; `main` is not on its source side.
    assert_eq!(word(&found, "DOMAIN-NO-DATA"), "PASS");
}

#[test]
fn a_gap_inside_one_component_that_closes_a_module_cycle_is_kept() {
    // `domain.index -> domain.order` exists, so `order -> index` closes a module cycle.
    let shown = [format!("{ORDER} -> {INDEX}")];
    let found = run(
        unnamed,
        both(dropping, gap(ORDER, INDEX)),
        dropping_settings(),
    )
    .unwrap_or_else(failed);
    assert!(
        held(&found, "MODULE-CYCLES", &texts(&shown)),
        "{:?}",
        found.0
    );
    assert_eq!(word(&found, "COMPONENT-CYCLES"), "PASS");
    assert_eq!(word(&found, "LAYOUT"), "PASS");
    assert!(run_held(&found, &texts(&shown)));
    // Without a module cycle rule the drop rule drops the gap.
    let contract = both(unnamed, without("MODULE-CYCLES"));
    let dropped = run(
        contract,
        both(dropping, gap(ORDER, INDEX)),
        dropping_settings(),
    )
    .unwrap_or_else(failed);
    assert!(all_pass(&dropped), "{dropped:?}");
}

#[test]
fn a_gap_along_a_requires_that_closes_a_component_cycle_is_kept() {
    // domain requires presentation, and presentation reaches domain: `order -> page` closes a
    // component cycle. Without the module cycle rule only the component part keeps it.
    let requires = both(unnamed, |contract: &mut Vec<(&'static str, Value)>| {
        contract[1].1["requires"] = json!([{"component": "presentation", "rationale": "A test.",
            "through": [], "modules": [PAGE]}]);
        if let Some(rules) = contract[0].1["rules"].as_array_mut() {
            rules.retain(|rule| rule["id"] != "MODULE-CYCLES");
        }
    });
    let shown = [format!("{ORDER} -> {PAGE}")];
    let found = run(
        requires,
        both(dropping, gap(ORDER, PAGE)),
        dropping_settings(),
    )
    .unwrap_or_else(failed);
    assert!(
        held(&found, "COMPONENT-CYCLES", &texts(&shown)),
        "{:?}",
        found.0
    );
    assert!(run_held(&found, &texts(&shown)));
}

#[test]
fn an_unseen_source_holds_edge_readers_and_assignment_but_not_layout() {
    // AD-2260: the missing source can hide an assignment violation, but the pair is not layout evidence.
    let shown = [format!("shop.nowhere -> {}", MAIN.0)];
    let found = run(unchanged, gap("shop.nowhere", MAIN.0), rooted()).unwrap_or_else(failed);
    for rule in [
        "ASSIGNMENT",
        "EXTERNAL-SHOP",
        "DOMAIN-NO-DATA",
        "DATA-PEERS",
    ] {
        assert!(
            held(&found, rule, &texts(&shown)),
            "{rule}: {:?}",
            found.0.get(rule)
        );
    }
    assert_eq!(found.0["LAYOUT"], ("PASS".to_owned(), None));
}
