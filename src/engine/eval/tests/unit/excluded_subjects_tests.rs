// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! A rule side that only the excluded sources hold (#3038, AD-4099): only the cause changes.
//!
//! Each case derives the H-typescript model twice, without and with one named excluded source,
//! and checks that every rule keeps its verdict while the hold names the cause.

use super::scope_tests::{add_rule, head, with};
use crate::{evaluate, Verdict};
use archkeel_facts::envelope::ExcludedSource;
use archkeel_facts::ids::ModuleName;
use archkeel_model::{Cause, Reason};
use serde_json::{json, Value};

const LEFT_OUT: &str = "shop.legacy.old";

/// The verdict word of each rule and the holds of `rule`. `builtin` adds an import of that builtin
/// target to the main module, so the part has one builtin name.
fn run(
    rule: Value,
    excluded: Option<&str>,
    builtin: Option<&str>,
) -> (Vec<(String, &'static str)>, Vec<Reason>) {
    let id = rule["id"].as_str().unwrap_or_default().to_owned();
    let contract = crate::tests::contract(|c| add_rule(c, rule)).expect("contract");
    let archived = crate::tests::reply_or_refusal(|_| {}).expect("reply");
    let mut observed = archived.reply().clone();
    if let Some(name) = builtin {
        let target = archkeel_facts::envelope::Target::Builtin {
            import_id: archkeel_facts::ids::FactId::new("IMP-builtin"),
            name: name.to_owned(),
        };
        crate::evidence_scope_tests::add_import(
            &mut observed,
            "IMP-builtin",
            "EVD-builtin",
            "src/main.ts",
            "shop.src.main_x2e_ts",
            name,
            name,
            target,
        );
        // `add_import` takes the first name segment as the package; this module lies in `shop.src`.
        let mut value = serde_json::to_value(&observed).expect("reply as JSON");
        set_source_package(&mut value, "IMP-builtin", "shop.src");
        observed = serde_json::from_value(value).expect("reply from JSON");
    }
    if let Some(module) = excluded {
        observed.facts.excluded_sources.push(ExcludedSource {
            path: "src/legacy/old.ts".to_owned(),
            module: Some(ModuleName::new(module)),
        });
    }
    let reply = archkeel_admission::ingest_typed(observed).expect("ingest");
    let model = crate::tests::derive_model(&contract, &reply, crate::tests::shop_settings())
        .expect("model");
    let outcomes = evaluate(&model, None);
    let mut holds = outcomes
        .iter()
        .find(|outcome| outcome.rule() == id)
        .map(|outcome| outcome.result().holds().to_vec())
        .unwrap_or_default();
    // A rule that is not binding carries the cause in its scope state (`Scope::rule_state`).
    let contract_rule = model
        .contract()
        .rules()
        .iter()
        .find(|rule| archkeel_contract::head_of(rule).id().as_text() == id)
        .expect("rule");
    let reads = crate::gap_effects::reads_edges_or_code(&model, contract_rule);
    let (state, _) = crate::proof::Scope::of(&model).rule_state(&model, contract_rule, reads);
    holds.extend(state);
    let verdicts = outcomes
        .iter()
        .map(|outcome| {
            let word = match outcome.decision().verdict() {
                Verdict::Pass(_) => "PASS",
                Verdict::Fail => "FAIL",
                Verdict::Unknown => "UNKNOWN",
            };
            (outcome.rule().to_owned(), word)
        })
        .collect();
    (verdicts, holds)
}

fn construct(id: &str, source: &str, effect: Option<&str>) -> Value {
    let mut rule = with(
        head(id, "forbidden_construct"),
        json!({"source": source, "constructs": ["string_literal_compare"], "allowed_sources": []}),
    );
    if let Some(effect) = effect {
        rule["effect"] = json!(effect);
    }
    rule
}

/// Every verdict stays; the rule holds `expected` with the excluded source and `NoRuleSubjects`
/// without it.
fn only_the_cause_changes(rule: Value, excluded: &str, expected: Option<Cause>) {
    the_cause_changes_with(rule, excluded, expected, None);
}

fn the_cause_changes_with(
    rule: Value,
    excluded: &str,
    expected: Option<Cause>,
    builtin: Option<&str>,
) {
    let id = rule["id"].as_str().unwrap_or_default().to_owned();
    let (before, before_holds) = run(rule.clone(), None, builtin);
    let (after, after_holds) = run(rule, Some(excluded), builtin);
    assert_eq!(before, after, "no verdict changes");
    let none = Reason::NotComplete(Cause::NoRuleSubjects(id.clone()));
    let only = Reason::NotComplete(Cause::ExcludedSubjectsOnly(id.clone()));
    match expected {
        Some(cause) => {
            assert!(before_holds.contains(&none), "{before_holds:?}");
            assert!(
                after_holds.contains(&Reason::NotComplete(cause.clone())),
                "{after_holds:?}"
            );
            if cause == Cause::NoRuleSubjects(id.clone()) {
                assert!(!after_holds.contains(&only), "{after_holds:?}");
            } else {
                assert!(!after_holds.contains(&none), "{after_holds:?}");
            }
        }
        None => {
            assert!(!after_holds.contains(&only), "{after_holds:?}");
            assert_eq!(
                before_holds.contains(&none),
                after_holds.contains(&none),
                "{after_holds:?}"
            );
        }
    }
}

#[test]
fn a_binding_side_only_in_excluded_sources_names_them() {
    let id = "LEGACY";
    only_the_cause_changes(
        construct(id, "shop.legacy", None),
        LEFT_OUT,
        Some(Cause::ExcludedSubjectsOnly(id.to_owned())),
    );
}

#[test]
fn a_non_binding_side_only_in_excluded_sources_names_them() {
    let id = "LEGACY-WARN";
    only_the_cause_changes(
        construct(id, "shop.legacy", Some("warn")),
        LEFT_OUT,
        Some(Cause::ExcludedSubjectsOnly(id.to_owned())),
    );
}

#[test]
fn a_side_that_matches_nothing_keeps_no_rule_subjects() {
    let id = "ABSENT";
    only_the_cause_changes(
        construct(id, "shop.absent", None),
        LEFT_OUT,
        Some(Cause::NoRuleSubjects(id.to_owned())),
    );
}

#[test]
fn a_production_source_and_an_excluded_target_name_the_excluded_side() {
    let id = "INTO-LEGACY";
    let rule = with(
        head(id, "forbidden_dependency"),
        json!({"source": "shop", "target": "shop.legacy", "include_type_checking": true}),
    );
    only_the_cause_changes(
        rule,
        LEFT_OUT,
        Some(Cause::ExcludedSubjectsOnly(id.to_owned())),
    );
}

#[test]
fn a_scope_with_production_and_excluded_modules_stays_as_today() {
    only_the_cause_changes(construct("WHOLE", "shop", None), "shop.legacy.old", None);
}

/// Review F3 (#3055): a left-out module has the builtin names of its part, as on main. A
/// `forbidden_dependency` from a source that only the excluded sources hold to the builtin `fs`
/// names the excluded side, not "no rule subjects".
#[test]
fn an_excluded_source_and_a_builtin_target_name_the_excluded_side() {
    let id = "LEGACY-FS";
    let rule = with(
        head(id, "forbidden_dependency"),
        json!({"source": "shop.legacy", "target": "fs", "include_type_checking": true}),
    );
    the_cause_changes_with(
        rule,
        LEFT_OUT,
        Some(Cause::ExcludedSubjectsOnly(id.to_owned())),
        Some("fs"),
    );
}

fn set_source_package(value: &mut Value, id: &str, package: &str) {
    match value {
        Value::Object(map) if map.get("id").and_then(Value::as_str) == Some(id) => {
            map["data"]["source_package"] = json!(package);
        }
        Value::Object(map) => map
            .values_mut()
            .for_each(|item| set_source_package(item, id, package)),
        Value::Array(items) => {
            (items.iter_mut()).for_each(|item| set_source_package(item, id, package))
        }
        _ => {}
    }
}
