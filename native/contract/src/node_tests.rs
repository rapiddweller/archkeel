// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::{parse_node, NODE_SCHEMA};
use crate::{DecidedBy, ErrorKind, Lifecycle};
use serde_json::json;

#[test]
fn reads_node_fields_with_the_contract_readers() {
    let node = json!({
        "schema": NODE_SCHEMA,
        "id": "order-api",
        "responsibilities": ["Take orders."],
        "forbidden_responsibilities": ["Do not process payments."],
        "layer": "entry",
        "planned": ["shop.order:Cancel"],
        "requires": [{"component": "payments", "rationale": "Charge the order.",
                      "through": ["shop.pay:charge"]}],
        "scan": {"language": "python", "roots": ["src"], "namespace": "shop"},
        "rules": [],
        "declarations": {}
    });
    let parsed = parse_node(node.to_string().as_bytes()).unwrap();
    let component = parsed.component();
    assert_eq!(component.id().as_text(), "order-api");
    assert_eq!(component.label().as_text(), "order-api");
    assert!(component.packages().is_empty());
    assert!(component.exact_modules().is_empty());
    assert_eq!(component.lifecycle(), &Some(Lifecycle::Planned));
    assert_eq!(
        component.planned().as_ref().unwrap()[0].as_text(),
        "shop.order:Cancel"
    );
    assert_eq!(
        component.requires().as_ref().unwrap()[0].through()[0].as_text(),
        "shop.pay:charge"
    );
    assert_eq!(parsed.scan().unwrap().roots(), &["src"]);
    assert!(parsed.declarations().is_some());
}

#[test]
fn rejects_unknown_generations() {
    for raw in [
        br#"{"schema_version":"3.26.0","components":[],"rules":[]}"#.as_slice(),
        br#"{"schema":"archkeel-contract-6","id":"shop"}"#,
        br#"{"schema":5}"#,
    ] {
        let error = parse_node(raw).unwrap_err();
        assert_eq!(error.kind, ErrorKind::Version);
        assert!(error.message.contains("generation is not supported"));
    }
}

#[test]
fn rejects_bad_node_fields() {
    let valid = json!({
        "schema": NODE_SCHEMA,
        "id": "shop",
        "responsibilities": [],
        "forbidden_responsibilities": []
    });
    for (field, value) in [
        ("label", json!("Shop")),
        ("id", json!("shop/api")),
        ("public", json!(["shop:bad:entry"])),
        (
            "requires",
            json!([{"component": "api", "rationale": "Call the API.",
                             "decided_by": "reviewer"}]),
        ),
    ] {
        let mut node = valid.clone();
        node[field] = value;
        assert_eq!(
            parse_node(node.to_string().as_bytes()).unwrap_err().kind,
            ErrorKind::Invalid
        );
    }
    let duplicate = format!(r#"{{"id":"another",{}"#, &valid.to_string()[1..]);
    assert_eq!(
        parse_node(duplicate.as_bytes()).unwrap_err().kind,
        ErrorKind::DuplicateKey
    );
    assert_eq!(parse_node(b"{").unwrap_err().kind, ErrorKind::Invalid);
}

#[test]
fn decisions_are_optional_and_use_the_existing_decider_type() {
    let node = json!({
        "schema": NODE_SCHEMA,
        "id": "shop",
        "responsibilities": [],
        "forbidden_responsibilities": [],
        "decided_by": "architect",
        "requires": [
            {"component": "payments", "rationale": "Charge the order.", "decided_by": "agent"},
            {"component": "delivery", "rationale": "Send the order."}
        ]
    });
    let parsed = parse_node(node.to_string().as_bytes()).unwrap();
    assert_eq!(parsed.component().decided_by(), &Some(DecidedBy::Architect));
    let requires = parsed.component().requires().as_ref().unwrap();
    assert_eq!(requires[0].decided_by(), &Some(DecidedBy::Agent));
    assert_eq!(requires[1].decided_by(), &None);
}
