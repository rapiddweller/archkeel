// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! #3055: the optional `ecosystem` of an `external_dependency_scope` rule.

use crate::grammar::parse::parse_node_document;
use serde_json::{json, Value};

fn scope_node(ecosystem: Option<Value>) -> Value {
    let mut node = json!({"schema":"archkeel-contract-6","id":"app","responsibilities":["Check."],
        "rules":[{"id":"TEMPFILE","kind":"external_dependency_scope","rationale":"Own temp dirs.",
            "provenance":["README.md"],"decided_by":"architect","dependency":"tempfile",
            "allowed_sources":["app.runner"]}]});
    if let Some(ecosystem) = ecosystem {
        node["rules"][0]["ecosystem"] = ecosystem;
    }
    node
}

fn written(node: &Value) -> Result<Value, String> {
    let parsed =
        parse_node_document(node.to_string().as_bytes(), true).map_err(|e| e.to_string())?;
    let projected = crate::grammar::projection::project(&parsed).map_err(|e| format!("{e:?}"))?;
    Ok(serde_json::to_value(crate::node_write::Rules(&projected.rules)).unwrap())
}

#[test]
fn an_ecosystem_round_trips_and_its_absence_or_null_writes_nothing() {
    for ecosystem in [
        None,
        Some(json!("cargo")),
        Some(json!({"standard": "python"})),
    ] {
        let node = scope_node(ecosystem.clone());
        let rules = written(&node).unwrap();
        assert_eq!(rules, node["rules"]);
        assert_eq!(rules[0].get("ecosystem").cloned(), ecosystem);
    }
    let rules = written(&scope_node(Some(json!(null)))).unwrap();
    assert_eq!(rules, scope_node(None)["rules"]);
}

#[test]
fn an_unknown_ecosystem_is_refused() {
    for bad in [
        json!("crates"),
        json!("Cargo"),
        json!("standard"),
        json!({"standard": "cobol"}),
        json!({"standard": "python", "more": 1}),
        json!({"registry": "cargo"}),
        json!(3),
    ] {
        let refused = written(&scope_node(Some(bad.clone()))).unwrap_err();
        assert!(refused.contains("ecosystem"), "{bad}: {refused}");
    }
}
