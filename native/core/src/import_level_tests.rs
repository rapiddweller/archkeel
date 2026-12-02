// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The native contract at import level, for the tests that load it beside a TypeScript reply.

use serde_json::Value;

use crate::engine::tests::NATIVE_CONTRACT;

/// The native contract without the rules that need symbol facts: a TypeScript reply is import
/// level only, and the core refuses such rules at contract load.
pub(crate) fn import_level_contract() -> String {
    const SYMBOL_RULES: [&str; 12] = [
        "call_owner",
        "forbidden_call_argument",
        "catalog_argument",
        "catalog_use",
        "forbidden_effect_under_condition",
        "forbidden_construct",
        "source_ownership",
        "symbol_placement",
        "boundary_types",
        "bounded_numeric_operand",
        "protocol_declarations",
        "unused_public",
    ];
    let mut document: Value =
        serde_json::from_str(NATIVE_CONTRACT).expect("the native contract is JSON");
    if let Some(rules) = document["rules"].as_array_mut() {
        rules.retain(|rule| {
            let kind = rule["kind"].as_str().unwrap_or_default();
            !SYMBOL_RULES.contains(&kind) && rule.get("target_symbol").is_none()
        });
    }
    let components = document["components"].as_array_mut().into_iter().flatten();
    for component in components {
        if let Some(public) = component.get_mut("public").and_then(Value::as_array_mut) {
            public.retain(|entry| !entry.as_str().is_some_and(|entry| entry.contains(':')));
        }
        let requires = component.get_mut("requires").and_then(Value::as_array_mut);
        for required in requires.into_iter().flatten() {
            strip_symbol_ports(required);
        }
    }
    document.to_string()
}

/// Remove the symbol-level ports of one `requires` entry.
fn strip_symbol_ports(required: &mut Value) {
    let Some(through) = required.get_mut("through").and_then(Value::as_array_mut) else {
        return;
    };
    through.retain(|port| !port.as_str().is_some_and(|port| port.contains(':')));
    if through.is_empty() {
        required
            .as_object_mut()
            .map(|entry| entry.remove("through"));
    }
}

/// The number of rules of the import-level native contract.
pub(crate) fn import_level_rule_count() -> usize {
    let document: Value =
        serde_json::from_str(&import_level_contract()).expect("the native contract is JSON");
    document["rules"].as_array().map_or(0, Vec::len)
}
