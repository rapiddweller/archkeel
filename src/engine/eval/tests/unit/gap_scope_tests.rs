// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The rules that a kept pair gap holds (slice S7, AD-384 point 4), over the frozen H-typescript
//! reply with its scan root `src`. Each planted gap names the rules that it MUST hold and the
//! rules that it must not hold. The run stays UNKNOWN and names each kept gap.

use std::collections::BTreeMap;

use crate::Verdict;
use archkeel_model::{Cause, Reason, Settings};
use serde_json::{json, Value};

use crate::direction_tests::{both, point, unchanged, MAIN, PAGE_IMPORT};
use crate::evaluate;
use crate::tests::{contract, reply, set_rule, shop_settings};

/// The shop settings with the scan root of `fixtures/H-typescript/archkeel.toml`.
pub(crate) fn rooted() -> Settings {
    shop_settings().with_roots(vec!["src".to_owned()])
}

/// The verdict word and the reason of each rule, and the reason of the run.
pub(crate) type Run = (
    BTreeMap<String, (String, Option<Reason>)>,
    Result<(), Reason>,
);

pub(crate) fn run(
    contract_change: impl FnOnce(&mut Vec<(&'static str, Value)>),
    reply_change: impl FnOnce(&mut Value),
    settings: Settings,
) -> Option<Run> {
    let contract = contract(contract_change)?;
    let reply = reply(reply_change)?;
    let reply = if reply.reply().facts.profile == archkeel_facts::envelope::Profile::Rust {
        let mut typed = reply.reply().clone();
        typed.facts.written_sites = Some(fixture_doors(&typed.facts));
        archkeel_admission::ingest_typed(typed).ok()?
    } else {
        reply
    };
    let model = crate::tests::derive_model(&contract, &reply, settings).ok()?;
    let rules = evaluate(&model, None)
        .iter()
        .map(|outcome| {
            let decision = outcome.decision();
            let word = match decision.verdict() {
                Verdict::Pass(_) => "PASS",
                Verdict::Fail => "FAIL",
                Verdict::Unknown => "UNKNOWN",
            };
            let found = (word.to_owned(), decision.reason().cloned());
            (outcome.rule().to_owned(), found)
        })
        .collect();
    Some((rules, crate::scope_order::run(&model)))
}

/// A gap `source -> module` in the coverage and the unknowns of the reply.
pub(crate) fn gap(source: &'static str, module: &'static str) -> impl FnOnce(&mut Value) + Clone {
    move |reply: &mut Value| {
        let gaps = reply["facts"]["coverage"]["gaps"].as_array_mut().unwrap();
        let id = format!("UNKNOWN-{:016x}", 0xaa + gaps.len());
        let gap = json!({
            "id": id, "evidence_class": "UNKNOWN", "area": "source",
            "kind": "collection_gap", "title": "pair", "subjects": [module],
            "evidence_ids": [], "fact_ids": [], "rule_ids": [], "provenance": [],
            "data": {"reason": "pair", "module": module, "source_module": source}
        });
        gaps.push(gap);
        reply["facts"]["sections"][1]["records"] = json!(gaps);
        reply["facts"]["coverage"]["full_scope"] = json!(false);
    }
}

/// A run that did not load: no rule, so every assertion on a rule fails.
pub(crate) fn failed() -> Run {
    (BTreeMap::new(), Err(Reason::NoSubjects))
}

pub(crate) const PAGE: &str = "shop.src.presentation.page_x2e_ts";
pub(crate) const ORDER: &str = "shop.src.domain.order_x2e_ts";
pub(crate) const INDEX: &str = "shop.src.domain.index_x2e_ts";
pub(crate) const LOCAL: &str = "shop.src.data.local_x2e_ts";

pub(crate) fn word(found: &Run, rule: &str) -> String {
    found
        .0
        .get(rule)
        .map(|(word, _)| word.clone())
        .unwrap_or_default()
}

/// True when the rule is UNKNOWN because the gaps `shown` hold it.
pub(crate) fn held(found: &Run, rule: &str, shown: &[&str]) -> bool {
    match found.0.get(rule) {
        Some((word, Some(Reason::NotComplete(Cause::PairGaps(gaps))))) => {
            word == "UNKNOWN" && gaps.shown() == shown && gaps.count() == shown.len()
        }
        _ => false,
    }
}

/// The run names the kept gaps.
pub(crate) fn run_held(found: &Run, shown: &[&str]) -> bool {
    matches!(&found.1, Err(Reason::NotComplete(Cause::PairGaps(gaps))) if gaps.shown() == shown)
}

/// The host accepts a coverage gap of `complete_requires` with its dependency scope proof only
/// from a runtime that can carry it (AD-380 point 3, AD-418). This reply's runtime cannot, so a
/// kept gap holds the rule as a fact.
pub(crate) fn requires_held(found: &Run) -> bool {
    matches!(
        found.0.get("REQUIRES"),
        Some((word, Some(Reason::NotComplete(Cause::PairGaps(_))))) if word == "UNKNOWN"
    )
}

#[test]
fn the_clean_run_with_its_root_passes_each_rule_and_the_run() {
    let found = run(unchanged, unchanged, rooted()).unwrap_or_else(failed);
    assert_eq!(found.0.len(), 9, "each rule has a verdict");
    for (rule, (word, why)) in &found.0 {
        assert_eq!((word.as_str(), why), ("PASS", &None), "{rule}");
    }
    assert_eq!(found.1, Ok(()));
}

#[test]
fn a_return_path_in_the_observed_graph_holds_both_cycle_rules() {
    // The observed main -> page edge gives the gap a return path at both levels.
    let shown = [format!("{PAGE} -> {}", MAIN.0)];
    let shown: Vec<&str> = shown.iter().map(String::as_str).collect();
    let found = run(unchanged, gap(PAGE, MAIN.0), rooted()).unwrap_or_else(failed);
    for rule in [
        "LAYOUT",
        "ASSIGNMENT",
        "EXTERNAL-COMPLETE",
        "EXTERNAL-SHOP",
        "DOMAIN-NO-DATA",
        "DATA-PEERS",
    ] {
        assert_eq!(word(&found, rule), "PASS", "{rule}");
    }
    assert!(held(&found, "COMPONENT-CYCLES", &shown));
    assert!(held(&found, "MODULE-CYCLES", &shown));
    assert!(requires_held(&found), "{:?}", found.0.get("REQUIRES"));
    assert!(run_held(&found, &shown));
}

#[test]
fn two_possible_edges_can_close_a_cycle_at_both_levels() {
    let forward = gap(LOCAL, PAGE);
    let back = gap(PAGE, LOCAL);
    let single = run(unchanged, back.clone(), rooted()).unwrap_or_else(failed);
    let cycle = run(unchanged, both(forward, back), rooted()).unwrap_or_else(failed);
    let shown = [format!("{LOCAL} -> {PAGE}"), format!("{PAGE} -> {LOCAL}")];
    let shown = shown.each_ref().map(String::as_str);
    for rule in ["COMPONENT-CYCLES", "MODULE-CYCLES"] {
        assert_eq!(word(&single, rule), "PASS", "{:?}", single.0);
        assert!(held(&cycle, rule, &shown), "{:?}", cycle.0);
    }
}

#[test]
fn a_scoped_cycle_can_reach_a_selected_member_that_is_not_a_gap_end() {
    let scope = |label| {
        move |contract: &mut Vec<(&'static str, Value)>| {
            for rule in contract[0].1["rules"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .filter(|rule| rule["kind"] == "no_component_cycles")
            {
                rule["components"] = json!([label]);
            }
        }
    };
    // main -> page -> index is observed. The possible index -> main reaches domain.
    let forward = gap(PAGE, MAIN.0);
    let back = gap(INDEX, MAIN.0);
    let inside = run(
        scope("domain"),
        both(forward.clone(), back.clone()),
        rooted(),
    )
    .unwrap_or_else(failed);
    let outside = run(scope("data"), both(forward, back), rooted()).unwrap_or_else(failed);
    let shown = [
        format!("{PAGE} -> {}", MAIN.0),
        format!("{INDEX} -> {}", MAIN.0),
    ];
    let shown = shown.each_ref().map(String::as_str);
    assert!(held(&inside, "MODULE-CYCLES", &shown), "{:?}", inside.0);
    assert!(held(&inside, "COMPONENT-CYCLES", &shown), "{:?}", inside.0);
    // main -> local and repository -> order join the same component cycle, but not the module cycle.
    assert!(
        held(&outside, "COMPONENT-CYCLES", &shown),
        "{:?}",
        outside.0
    );
    assert_eq!(word(&outside, "MODULE-CYCLES"), "PASS");

    let out_of_scope = run(
        scope("shop"),
        both(gap(LOCAL, PAGE), gap(PAGE, LOCAL)),
        rooted(),
    )
    .unwrap_or_else(failed);
    assert_eq!(word(&out_of_scope, "COMPONENT-CYCLES"), "PASS");
    assert_eq!(word(&out_of_scope, "MODULE-CYCLES"), "PASS");
}

#[test]
fn an_unseen_module_holds_edges_and_in_scope_assignment_but_not_layout() {
    let shown = [format!("{} -> shop.nowhere", MAIN.0)];
    let shown: Vec<&str> = shown.iter().map(String::as_str).collect();
    let found = run(unchanged, gap(MAIN.0, "shop.nowhere"), rooted()).unwrap_or_else(failed);
    for rule in [
        "ASSIGNMENT",
        "EXTERNAL-COMPLETE",
        "EXTERNAL-SHOP",
        "DOMAIN-NO-DATA",
        "DATA-PEERS",
        "COMPONENT-CYCLES",
        "MODULE-CYCLES",
    ] {
        assert!(
            held(&found, rule, &shown),
            "{rule}: {:?}",
            found.0.get(rule)
        );
    }
    // AD-2260: a missing edge cannot change layout. An unseen, unowned module in `shop`
    // can still hide an assignment violation.
    assert_eq!(word(&found, "LAYOUT"), "PASS");
    let restricted = run(
        |contract| set_rule(contract, "ASSIGNMENT", "source", json!("shop.src")),
        gap(MAIN.0, "shop.nowhere"),
        rooted(),
    )
    .unwrap_or_else(failed);
    assert_eq!(word(&restricted, "ASSIGNMENT"), "PASS");
    assert!(requires_held(&found), "{:?}", found.0.get("REQUIRES"));
    assert!(run_held(&found, &shown));
}

#[test]
fn losing_the_owner_or_observation_of_a_cycle_end_does_not_close_the_proof() {
    let ambiguous = |contract: &mut Vec<(&'static str, Value)>| {
        contract[2].1["modules"] = json!([LOCAL, "shop.src.data.remote_x2e_ts", PAGE]);
    };
    for (contract, source) in [
        (unchanged as fn(&mut Vec<(&'static str, Value)>), PAGE),
        (ambiguous, PAGE),
        (unchanged, "shop.unseen"),
    ] {
        let found = run(contract, gap(source, MAIN.0), rooted()).unwrap_or_else(failed);
        for rule in ["MODULE-CYCLES", "COMPONENT-CYCLES"] {
            assert_eq!(word(&found, rule), "UNKNOWN", "{source}: {:?}", found.0);
        }
    }
}

#[test]
fn a_gap_from_the_source_side_to_the_target_side_holds_the_forbidden_and_the_sibling_rule() {
    let shown = [format!("{ORDER} -> {LOCAL}")];
    let shown: Vec<&str> = shown.iter().map(String::as_str).collect();
    let found = run(unchanged, gap(ORDER, LOCAL), rooted()).unwrap_or_else(failed);
    assert!(held(&found, "DOMAIN-NO-DATA", &shown));
    assert!(held(&found, "DATA-PEERS", &shown));
    for rule in ["LAYOUT", "ASSIGNMENT", "EXTERNAL-COMPLETE", "EXTERNAL-SHOP"] {
        assert_eq!(word(&found, rule), "PASS", "{rule}");
    }
}

#[test]
fn a_gap_to_an_unowned_module_holds_the_forbidden_rule() {
    // v6 plant: the gap end is a module with no file (`shop.src.ghost`), which no directory owns: it can be on
    // the target side of DOMAIN-NO-DATA.
    let ghost = "shop.src.ghost";
    let shown = [format!("{ORDER} -> {ghost}")];
    let shown: Vec<&str> = shown.iter().map(String::as_str).collect();
    let found = run(unchanged, gap(ORDER, ghost), rooted()).unwrap_or_else(failed);
    assert!(
        held(&found, "DOMAIN-NO-DATA", &shown),
        "{:?}",
        found.0.get("DOMAIN-NO-DATA")
    );
    // The twin: the owned `main` is not on the target side, so the gap does not hold the rule.
    let owned = run(unchanged, gap(ORDER, MAIN.0), rooted()).unwrap_or_else(failed);
    assert_eq!(word(&owned, "DOMAIN-NO-DATA"), "PASS");
}

#[test]
fn a_cycle_through_a_retargeted_import_fails_both_levels_over_a_kept_gap() {
    // `presentation.page -> main` closes `main -> page`: a FAIL is a fact also with a gap.
    let found = run(
        unchanged,
        both(point(PAGE_IMPORT, MAIN.0, MAIN.1, false), gap(ORDER, LOCAL)),
        rooted(),
    )
    .unwrap_or_else(failed);
    assert_eq!(word(&found, "COMPONENT-CYCLES"), "FAIL");
    assert_eq!(word(&found, "MODULE-CYCLES"), "FAIL");
}
/// The profile of the replies of the Rust collector, as the facts crate names it.
const RUST_PROFILE: &str = "archkeel-rust-imports";

/// Give the synthetic Rust fixture the same measured dependencies as its frozen imports.
fn fixture_doors(facts: &archkeel_facts::envelope::Facts) -> archkeel_facts::door::WrittenSites {
    use archkeel_facts::door::{Configuration, Site, Use, WrittenSites};
    use archkeel_facts::envelope::Target;
    use archkeel_facts::Section;

    let sites = facts
        .sections
        .iter()
        .filter_map(|section| match section {
            Section::Imports(records) => Some(records),
            _ => None,
        })
        .flatten()
        .filter_map(|record| {
            let data = record.payload().data();
            let target = facts
                .imports
                .iter()
                .find(|target| target.import_id() == record.fact_id())?;
            let used = match target {
                Target::Local { module, .. } => Use::Entry {
                    module: module.as_str().to_owned(),
                    name: None,
                    identity: module.as_str().to_owned(),
                    member: None,
                    prefix: false,
                    origin: None,
                },
                Target::External { package, .. } => Use::External {
                    krate: package.as_str().to_owned(),
                    identity: package.as_str().to_owned(),
                    macro_path: None,
                },
                _ => return None,
            };
            Some(Site {
                source: data.source_module.as_str().to_owned(),
                target_kind: None,
                other_crate: false,
                evidence: record.evidence_ids.first()?.as_str().to_owned(),
                identity: None,
                used,
            })
        })
        .collect();
    WrittenSites {
        complete: true,
        configurations: vec![Configuration {
            sites,
            ..Configuration::default()
        }],
        ..WrittenSites::default()
    }
}

/// The H-typescript reply as a reply of the profile whose host drops an allowed pair gap: the
/// two sections of that profile, no feature and no construct. The modules stay the same.
pub(crate) fn dropping(reply: &mut Value) {
    let keep = |name: &Value| name == "imports" || name == "unknowns";
    if let Some(sections) = reply["facts"]["sections"].as_array_mut() {
        sections.retain(|section| keep(&section["name"]));
        // The records of the dropped sections are gone, so no record cites them.
        for record in sections
            .iter_mut()
            .flat_map(|s| s["records"].as_array_mut().into_iter().flatten())
        {
            record["fact_ids"] = json!([]);
        }
    }
    reply["facts"]["capabilities"] = json!({"constructs": [], "resolution_features": [],
                                             "sections": ["imports", "unknowns"]});
    reply["facts"]["profile"] = json!(RUST_PROFILE);
    // The validation table of the Rust collector (AD-688).
    reply["facts"]["validation"] = json!({
        "registered": [{"sections": ["imports", "unknowns"], "optional_sections": ["symbols"],
                        "features": [],
                        "optional_features": ["rust-crate-edges", "rust-item-routes-v1"],
                        "constructs": []}],
        "interface": {"feature": "rust-item-routes-v1"},
        "standard_library": RUST_PROFILE,
    });
    // The collector of a profile names itself as the adapter (AD-388).
    reply["facts"]["adapter"]["name"] = json!(RUST_PROFILE);
}

/// The rooted settings of a dropping reply.
pub(crate) fn dropping_settings() -> Settings {
    Settings::new(
        "shop".to_owned(),
        Some(archkeel_facts::envelope::Profile::Rust.analysis_capabilities()),
        Vec::new(),
    )
    .with_producer(archkeel_model::Producer::Trusted)
    .with_roots(vec!["src".to_owned()])
}

#[test]
fn empty_target_keeps_unknown_source_and_indirect_scope() {
    let normal = run(unchanged, gap(PAGE, ""), rooted()).unwrap_or_else(failed);
    assert_eq!(word(&normal, "DOMAIN-NO-DATA"), "PASS");
    let unseen = run(unchanged, gap("shop.unseen", ""), rooted()).unwrap_or_else(failed);
    assert_eq!(word(&unseen, "DOMAIN-NO-DATA"), "UNKNOWN", "{:?}", unseen.0);
    assert!(held(&unseen, "DOMAIN-NO-DATA", &["shop.unseen -> "]));
    assert_eq!(word(&unseen, "LAYOUT"), "PASS");
    let indirect = |contract: &mut Vec<(&'static str, Value)>| {
        set_rule(contract, "DOMAIN-NO-DATA", "indirect", json!(true));
    };
    let found = run(indirect, gap(PAGE, ""), rooted()).unwrap_or_else(failed);
    assert_eq!(word(&found, "DOMAIN-NO-DATA"), "UNKNOWN", "{:?}", found.0);
    assert!(held(
        &found,
        "DOMAIN-NO-DATA",
        &["shop.src.presentation.page_x2e_ts -> "]
    ));
    assert_eq!(word(&found, "LAYOUT"), "PASS");
}

#[test]
fn empty_target_respects_the_source_of_a_source_symbol_rule() {
    let named = |contract: &mut Vec<(&'static str, Value)>| {
        set_rule(
            contract,
            "DOMAIN-NO-DATA",
            "target_symbol",
            json!("missing"),
        );
        set_rule(
            contract,
            "DOMAIN-NO-DATA",
            "source_symbol_only",
            json!(true),
        );
    };
    let related = run(named, gap(ORDER, ""), rooted()).unwrap_or_else(failed);
    let unrelated = run(named, gap(PAGE, ""), rooted()).unwrap_or_else(failed);
    assert_eq!(
        word(&related, "DOMAIN-NO-DATA"),
        "UNKNOWN",
        "{:?}",
        related.0
    );
    assert!(held(
        &related,
        "DOMAIN-NO-DATA",
        &["shop.src.domain.order_x2e_ts -> "]
    ));
    assert!(!held(
        &unrelated,
        "DOMAIN-NO-DATA",
        &["shop.src.presentation.page_x2e_ts -> "]
    ));
    assert_eq!(word(&unrelated, "DOMAIN-NO-DATA"), "UNKNOWN");
}

#[path = "pair_scope_mixed_tests.rs"]
mod mixed_tests;
