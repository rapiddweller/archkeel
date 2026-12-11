// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The rules that a dropped pair gap holds (AD-418).

use archkeel_contract::Contract;

use super::holds;
use crate::pair_reads::reads;
use archkeel_model::PairGap;

const HEAD: &str = r#""rationale": "r", "provenance": ["p"], "decided_by": "architect""#;

/// The contract of a root node with `rules` (JSON text of a list) and the nodes `a` and `b`, one directory each; the
/// extra fields (JSON members, no leading comma) are added to the node `a` and `b`.
fn two_nodes(rules: &str, extra_a: &str, extra_b: &str) -> Option<Contract> {
    let mut root = archkeel_contract::testing::node("shop");
    root["rules"] = serde_json::from_str(rules).ok()?;
    let node = |id: &str, extra: &str| -> Option<serde_json::Value> {
        let mut node = archkeel_contract::testing::node(id);
        if !extra.is_empty() {
            let more: serde_json::Value = serde_json::from_str(&format!("{{{extra}}}")).ok()?;
            node.as_object_mut()?.extend(more.as_object()?.clone());
        }
        Some(node)
    };
    let (a, b) = (node("a", extra_a)?, node("b", extra_b)?);
    archkeel_contract::testing::tree(&[("", root), ("a", a), ("b", b)])
        .ok()
        .map(|tree| tree.comparison().clone())
}

/// The one rule of a contract of two components `a` and `b`.
fn rule(kind_and_fields: &str) -> Option<Contract> {
    two_nodes(
        &format!(r#"[{{"id": "R", {kind_and_fields}, {HEAD}}}]"#),
        "",
        "",
    )
}

fn gap(observed: bool, external: bool) -> PairGap {
    PairGap {
        id: String::new(),
        source: "x.a.m".to_owned(),
        target: "x.b.n".to_owned(),
        observed,
        owners: [None, None],
        target_external: external,
        dispatch: false,
        execution: false,
        no_name_route: false,
        module_cycle: None,
        component_cycle: None,
    }
}

/// True when the dropped gap holds the rule, read with the components of its contract.
fn held(gap: &PairGap, contract: &Contract) -> bool {
    let reply = crate::tests::reply(|_| {});
    let model = reply.as_ref().and_then(|reply| {
        crate::tests::derive_model(contract, reply, crate::tests::shop_settings()).ok()
    });
    assert!(model.is_some(), "derive model for pair coverage");
    let Some(model) = model else { return false };
    let rule = &contract.rules()[0];
    let mut gap = gap.clone();
    gap.owners = ["a", "b"].map(|label| model.component(label));
    holds(&model, &gap, rule, &reads(rule, &model))
}

const CYCLES: &str = r#""kind": "no_component_cycles", "level": "module""#;
const REQUIRES: &str = r#""kind": "complete_requires""#;

#[test]
fn a_dropped_gap_between_two_seen_modules_can_still_hide_a_private_import() {
    for fields in [CYCLES, r#""kind": "no_component_cycles""#] {
        let Some(rule) = rule(fields) else { return };
        assert!(!held(&gap(true, true), &rule), "{fields}");
    }
    let Some(rule) = rule(REQUIRES) else { return };
    assert!(held(&gap(true, true), &rule));
}

#[test]
fn a_dropped_gap_to_a_module_that_the_scan_did_not_see_holds_the_cycle_and_requires_rules() {
    for fields in [CYCLES, REQUIRES] {
        let Some(rule) = rule(fields) else { return };
        assert!(held(&gap(false, false), &rule), "{fields}");
    }
}

#[test]
fn a_dropped_gap_into_a_module_with_an_external_import_holds_the_external_rules() {
    // A hidden edge into a module that imports an external package can re-export it.
    for fields in [
        r#""kind": "complete_external_scope", "source": "x""#,
        r#""kind": "external_dependency_scope", "dependency": "p", "allowed_sources": ["x.b"]"#,
    ] {
        let Some(rule) = rule(fields) else { return };
        assert!(held(&gap(true, true), &rule), "{fields}");
        assert!(!held(&gap(true, false), &rule), "{fields}");
    }
}

#[test]
fn a_dropped_gap_holds_a_forbidden_rule_whose_sides_it_joins_and_no_module_set() {
    let forward = r#""kind": "forbidden_dependency", "source": "x.a", "target": "x.b",
        "include_type_checking": true"#;
    let backward = r#""kind": "forbidden_dependency", "source": "x.b", "target": "x.a",
        "include_type_checking": true"#;
    let (Some(forward), Some(backward), Some(modules)) = (
        rule(forward),
        rule(backward),
        rule(r#""kind": "complete_assignment", "source": "x""#),
    ) else {
        return;
    };
    assert!(held(&gap(true, false), &forward));
    assert!(!held(&gap(true, false), &backward));
    assert!(!held(&gap(true, true), &modules));
}
