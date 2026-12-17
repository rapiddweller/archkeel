// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use crate::grammar::parse::parse_node_document;
use crate::NODE_SCHEMA;
use serde_json::{json, Value};

fn roundtrip(node: &Value) {
    let parsed = parse_node_document(node.to_string().as_bytes(), true).unwrap();
    let output = serde_json::to_value(&parsed).unwrap();
    assert_eq!(output, *node);
    assert_eq!(
        parse_node_document(output.to_string().as_bytes(), true).unwrap(),
        parsed
    );
}

#[test]
fn nested_uml_fields_keep_missing_null_empty_and_values() {
    let mut node = json!({
        "schema": NODE_SCHEMA, "id": "shop", "responsibilities": [],
        "forbidden_responsibilities": [], "declarations": {"uml": {
            "schema_version": "1.3.0", "entities": [{
                "id": "thing", "kind": "class", "qualified_name": "shop.Thing",
                "language": "python", "signature": {"parameters": [{"name": "x"}]},
                "visibility": {}
            }]
        }}
    });
    roundtrip(&node);
    for (field, values) in [
        ("annotation", vec![json!(null), json!("int")]),
        ("kind", vec![json!("positional")]),
        ("default", vec![json!(null), json!(""), json!("0")]),
        ("default_known", vec![json!(false), json!(true)]),
    ] {
        for value in values {
            let mut input = node.clone();
            input["declarations"]["uml"]["entities"][0]["signature"]["parameters"][0][field] =
                value;
            roundtrip(&input);
        }
    }
    for (field, values) in [
        ("kind", vec![json!("public"), json!("unknown")]),
        ("basis", vec![json!("declared"), json!("unknown")]),
        ("spelling", vec![json!(null), json!("Thing")]),
    ] {
        for value in values {
            let mut input = node.clone();
            input["declarations"]["uml"]["entities"][0]["visibility"][field] = value;
            roundtrip(&input);
        }
    }
    node["declarations"]["uml"]["entities"][0]["signature"] = json!({"returns": null});
    roundtrip(&node);
    for field in ["entities", "relationships", "scopes"] {
        let mut input = json!({
            "schema": NODE_SCHEMA, "id": "shop", "responsibilities": [],
            "forbidden_responsibilities": [], "declarations": {"uml": {
                "schema_version": "1.3.0"
            }}
        });
        input["declarations"]["uml"][field] = json!([]);
        roundtrip(&input);
    }
}

#[test]
fn uml_rejects_bad_nested_field_types() {
    for signature in [
        json!({"parameters": null}),
        json!({"parameters": [{"name": "x", "default_known": null}]}),
        json!({"parameters": [{"name": "x", "extra": true}]}),
    ] {
        let node = json!({
            "schema": NODE_SCHEMA, "id": "shop", "responsibilities": [],
            "forbidden_responsibilities": [], "declarations": {"uml": {
                "schema_version": "1.3.0", "entities": [{
                    "id": "thing", "kind": "class", "qualified_name": "shop.Thing",
                    "language": "python", "signature": signature
                }]
            }}
        });
        assert!(parse_node_document(node.to_string().as_bytes(), true).is_err());
    }
}
