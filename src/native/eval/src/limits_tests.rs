// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The symbol selector that each rule reads (AD-500).

use archkeel_contract::Contract;

use archkeel_facts::envelope::{LimitSupport, ProfileLimits};

use super::{stated_readers, symbol_readers};

/// The operation of `b` that is bound to the symbol `S` of its module: a public entry with a symbol.
const PUBLIC_SYMBOL: &str =
    r#""provides": [{"id": "p", "operations": [{"name": "s", "binding": "x.b:S"}]}]"#;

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

/// A contract of two components `a` and `b` and its rules.
fn contract(rules: &[&str], extra_a: &str, extra_b: &str) -> Option<Contract> {
    two_nodes(&format!("[{}]", rules.join(", ")), extra_a, extra_b)
}

fn forbid(id: &str, symbol: &str) -> String {
    format!(
        r#"{{"id": "{id}", "kind": "forbidden_dependency", "source": "x.a", "target": "x.b",
        "include_type_checking": true{symbol}, {HEAD}}}"#
    )
}

fn kind(id: &str, kind: &str) -> String {
    format!(r#"{{"id": "{id}", "kind": "{kind}", {HEAD}}}"#)
}

/// The reader of each rule of the contract, by rule id.
fn readers(rules: &[&str], extra_a: &str, extra_b: &str) -> Vec<(String, Vec<String>)> {
    let Some(contract) = contract(rules, extra_a, extra_b) else {
        return Vec::new();
    };
    contract
        .rules()
        .iter()
        .map(|rule| {
            let id = archkeel_contract::head_of(rule).id().as_text().to_owned();
            (id, symbol_readers(&contract, rule))
        })
        .collect()
}

fn pairs(expected: &[(&str, Option<&str>)]) -> Vec<(String, Vec<String>)> {
    expected
        .iter()
        .map(|(id, reader)| {
            (
                (*id).to_owned(),
                reader.iter().map(|value| (*value).to_owned()).collect(),
            )
        })
        .collect()
}

#[test]
fn a_target_symbol_holds_its_own_rule_and_each_interface_rule() {
    let rules = [
        &forbid("SYMBOL", r#", "target_symbol": "S""#),
        &forbid("MODULE", ""),
        &kind("REQUIRES", "complete_requires"),
        &kind("BOUNDARY", "interface_boundary"),
        &kind("CYCLES", "no_component_cycles"),
    ];
    assert_eq!(
        readers(&rules.map(String::as_str), "", ""),
        pairs(&[
            ("SYMBOL", Some("SYMBOL")),
            ("MODULE", None),
            ("REQUIRES", None),
            ("BOUNDARY", Some("SYMBOL")),
            ("CYCLES", None),
        ])
    );
}

#[test]
fn a_symbol_port_holds_each_complete_requires_rule_only() {
    let rules = [
        &forbid("MODULE", ""),
        &kind("REQUIRES", "complete_requires"),
        &kind("BOUNDARY", "interface_boundary"),
    ];
    // `b` publishes the operation `p.s` bound to the symbol `S`, or the module `x.b` as a whole.
    let port = r#""requires": [{"component": "b", "rationale": "r", "through": ["p.s"]}]"#;
    let module =
        r#""requires": [{"component": "b", "rationale": "r", "through": [], "modules": ["x.b"]}]"#;
    let rules = rules.map(String::as_str);
    assert_eq!(
        readers(&rules, port, PUBLIC_SYMBOL),
        // A grant can reach only an item that its provider publishes, so `b` also has a symbol public entry in
        // v6: the interface rule reads `b` too. The flat plant (a symbol port and no public entry) cannot exist.
        pairs(&[
            ("MODULE", None),
            ("REQUIRES", Some("a")),
            ("BOUNDARY", Some("b"))
        ])
    );
    assert!(readers(&rules, module, r#""modules": ["x.b"]"#)
        .iter()
        .all(|(_, r)| r.is_empty()));
}

#[test]
fn a_symbol_public_entry_holds_each_interface_rule_only() {
    let rules = [
        &forbid("MODULE", ""),
        &kind("REQUIRES", "complete_requires"),
        &kind("BOUNDARY", "interface_boundary"),
    ];
    let rules = rules.map(String::as_str);
    assert_eq!(
        readers(&rules, "", PUBLIC_SYMBOL),
        pairs(&[
            ("MODULE", None),
            ("REQUIRES", None),
            ("BOUNDARY", Some("b"))
        ])
    );
    let module = readers(&rules, "", r#""modules": ["x.b"]"#);
    assert!(module.iter().all(|(_, r)| r.is_empty()));
}

/// The rule that holds each rule of the contract under `stated` (AD-749), by rule id.
fn holds(rules: &[&str], extra_b: &str, stated: ProfileLimits) -> Vec<(String, Vec<String>)> {
    let Some(contract) = contract(rules, "", extra_b) else {
        return Vec::new();
    };
    contract
        .rules()
        .iter()
        .map(|rule| {
            let id = archkeel_contract::head_of(rule).id().as_text().to_owned();
            (id, stated_readers(&contract, rule, stated))
        })
        .collect()
}

fn surface(publication_surface: LimitSupport) -> ProfileLimits {
    ProfileLimits {
        dependency_symbols: LimitSupport::Unsupported,
        interface_boundary: LimitSupport::Supported,
        publication_surface,
    }
}

#[test]
fn a_publication_surface_reads_a_symbol_public_entry_and_no_target_symbol() {
    let public = PUBLIC_SYMBOL;
    let boundary = kind("BOUNDARY", "interface_boundary");
    let symbol = forbid("SYMBOL", r#", "target_symbol": "S""#);
    let alone = [boundary.as_str()];
    let both = [boundary.as_str(), symbol.as_str()];
    // Without the statement the symbol entry holds the rule (AD-500).
    assert_eq!(
        holds(&alone, public, surface(LimitSupport::Unsupported)),
        pairs(&[("BOUNDARY", Some("b"))])
    );
    assert_eq!(
        holds(&alone, public, surface(LimitSupport::Supported)),
        pairs(&[("BOUNDARY", None)])
    );
    // A `target_symbol` verdict reads every dependency name, so it still holds both rules.
    assert_eq!(
        holds(&both, public, surface(LimitSupport::Supported)),
        pairs(&[("BOUNDARY", Some("SYMBOL")), ("SYMBOL", Some("SYMBOL"))])
    );
}
