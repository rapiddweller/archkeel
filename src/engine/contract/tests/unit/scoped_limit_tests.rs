// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use crate::grammar::parse::parse_node_document;
use serde_json::json;

#[test]
fn scoped_limits_round_trip_and_refuse_invalid_applications() {
    let mut node = json!({"schema":"archkeel-contract-6","id":"app","responsibilities":["Check."],
        "rules":[{"id":"SIZE","rationale":"Limit size.","provenance":["README.md"],"decided_by":"architect"}]});
    let local = json!({"scope":{"module":"app.a"},"max":400});
    let row = &mut node["rules"][0];
    row["kind"] = json!("limit");
    row["metric"] = json!("physical_lines");
    row["unit"] = json!("file");
    row["source"] = json!({"include":["src/**/*.ts"]});
    row["max"] = json!(500);
    row["applications"] = json!([local]);
    for effect in ["measure", "warn", "enforce"] {
        node["rules"][0]["effect"] = json!(effect);
        let parsed = parse_node_document(node.to_string().as_bytes(), true).unwrap();
        let projected = crate::grammar::projection::project(&parsed).unwrap();
        assert_eq!(crate::is_binding(&projected.rules[0]), effect == "enforce");
        let written = serde_json::to_value(crate::node_write::Rules(&projected.rules)).unwrap();
        assert_eq!(written, node["rules"]);
    }
    for bad in [
        json!([]),
        json!([local, local]),
        json!([{"scope":{"module":"a","component":"b"},"max":1}]),
        json!([{"scope":{"component":"b"},"max":501}]),
        json!([{"scope":{"module":"x"},"max":0}]),
    ] {
        node["rules"][0]["applications"] = bad;
        assert!(parse_node_document(node.to_string().as_bytes(), true).is_err());
    }
}

fn limit_node() -> serde_json::Value {
    json!({"schema":"archkeel-contract-6","id":"app","responsibilities":["Check."],
        "rules":[{"id":"SIZE","kind":"limit","metric":"physical_lines","unit":"file","max":500,
            "source":{"include":["src/**"]},"rationale":"Limit size.",
            "provenance":["README.md"],"decided_by":"architect"}]})
}

fn refusal(node: &serde_json::Value) -> String {
    parse_node_document(node.to_string().as_bytes(), true)
        .map(|_| String::new())
        .unwrap_or_else(|error| error.to_string())
}

#[test]
fn an_effect_change_changes_the_canonical_contract() {
    let mut node = crate::testing::node("app");
    node["rules"] = json!([{"id":"R","kind":"complete_requires","rationale":"Check imports.",
        "provenance":["README.md"],"decided_by":"architect"}]);
    let digest = |node: &serde_json::Value| {
        let tree = crate::testing::tree(&[("", node.clone())]).unwrap();
        crate::canonical::canonical_digest(tree.root())
    };
    let omitted = digest(&node);
    node["rules"][0]["effect"] = json!("warn");
    let warning = digest(&node);
    assert_ne!(warning, omitted);
    node["rules"][0]["effect"] = json!("enforce");
    assert_ne!(warning, digest(&node));
}

#[test]
fn only_a_measurement_rule_can_use_measure() {
    let node = json!({"schema":"archkeel-contract-6","id":"app","responsibilities":["Check."],
        "rules":[{"id":"R","kind":"complete_requires","effect":"measure",
            "rationale":"Check imports.","provenance":["README.md"],"decided_by":"architect"}]});
    let error = refusal(&node);
    assert!(
        error.contains(".effect") && error.contains("limit"),
        "{error}"
    );
}

#[test]
fn a_limit_accepts_its_one_metric_and_unit() {
    assert_eq!(refusal(&limit_node()), "");
}

#[test]
fn an_unknown_metric_is_refused() {
    let mut node = limit_node();
    node["rules"][0]["metric"] = json!("nesting_depth");
    assert!(refusal(&node).contains("metric must be physical_lines"));
}

#[test]
fn an_unknown_unit_is_refused() {
    let mut node = limit_node();
    node["rules"][0]["unit"] = json!("function");
    assert!(refusal(&node).contains("unit must be file"));
}

#[test]
fn the_retired_file_size_kind_names_limit() {
    let mut node = limit_node();
    node["rules"][0]["kind"] = json!("file_size");
    assert!(refusal(&node).contains("use kind limit"));
}

#[test]
fn an_application_at_or_above_the_rule_max_is_refused() {
    for max in [500, 501] {
        let mut node = limit_node();
        node["rules"][0]["applications"] = json!([{"scope":{"module":"app.a"},"max":max}]);
        assert!(refusal(&node).contains("must lower the rule max"), "{max}");
    }
}
