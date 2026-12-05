// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::{parse_node, NODE_SCHEMA};
use crate::{DecidedBy, ErrorKind, Lifecycle};
use serde_json::json;

#[test]
fn directory_node_roundtrip_keeps_presence_and_typed_data() {
    let node = json!({
        "schema": NODE_SCHEMA, "id": "shop", "responsibilities": ["Sell orders."],
        "forbidden_responsibilities": [], "public": null, "planned": [],
        "requires": [
            {"component": "payments", "rationale": "Charge orders."},
            {"component": "delivery", "rationale": "Deliver orders.", "through": []}
        ],
        "scan": {"language": "python", "roots": ["src"], "namespace": "shop"},
        "rules": [],
        "declarations": null
    });
    let original = parse_node(node.to_string().as_bytes()).unwrap();
    let bytes = crate::serialize_node(&original).unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&bytes).unwrap(),
        node
    );
    let roundtrip = parse_node(&bytes).unwrap();
    assert_eq!(roundtrip, original);
}

#[test]
fn directory_serialization_refuses_declarations() {
    let mut node = json!({
        "schema": NODE_SCHEMA, "id": "shop", "responsibilities": [],
        "forbidden_responsibilities": [],
        "rules": [{
            "id": "unused", "kind": "unused_public", "source": "shop", "rationale": "Keep direction.",
            "provenance": ["design.md"], "decided_by": "architect"
        }]
    });
    let parsed = parse_node(node.to_string().as_bytes()).unwrap();
    assert!(crate::serialize_node(&parsed).is_ok());
    node["rules"] = json!([]);
    node["declarations"] = json!({"uml": {"schema_version": "1.0.0"}});
    let parsed = parse_node(node.to_string().as_bytes()).unwrap();
    assert!(crate::serialize_node(&parsed).is_err());
}

#[test]
fn directory_roundtrip_preserves_declaration_lists() {
    for declarations in [
        json!({}),
        json!({"public_api": [], "public_api_provenance": [], "compat": [],
            "measurement_budgets": [], "facade_budgets": [], "coupling_budgets": [],
            "premises": [], "window_patterns": [], "trojan_horse_reach": []}),
        json!({"public_api": ["shop:run"], "public_api_provenance": ["design.md"],
            "compat": [{"module": "shop.old", "target": "shop.new", "lifetime": "migration"}],
            "premises": [{"id": "p", "name": "standard_library_unchanged",
                "rationale": "No changes.", "provenance": ["design.md"]}]}),
        json!({"door_reach": [{"id": "reach", "module": "shop", "door": "eval",
            "line": 1, "loads": [], "covers": [], "changes": [], "user_code": false,
            "rationale": "Bound the site.", "provenance": ["design.md"]}]}),
    ] {
        let node = json!({
            "schema": NODE_SCHEMA, "id": "shop", "responsibilities": [],
            "forbidden_responsibilities": [], "declarations": declarations
        });
        let parsed = parse_node(node.to_string().as_bytes()).unwrap();
        let bytes = crate::serialize_node(&parsed).unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&bytes).unwrap(),
            node
        );
        assert_eq!(parse_node(&bytes).unwrap(), parsed);
    }
}

#[test]
fn directory_roundtrip_preserves_remaining_rule_fields() {
    let head = json!({
        "id": "rule", "rationale": "Keep direction.",
        "provenance": ["design.md"], "decided_by": "architect"
    });
    for fields in [
        json!({"kind": "file_size", "source": {"include": ["src/**"]}, "max_lines": 500}),
        json!({"kind": "file_size", "source": {"include": ["src/**"], "exclude": []}, "max_lines": 500}),
        json!({"kind": "unused_public", "source": "shop", "external_users": []}),
        json!({"kind": "unused_public", "source": "shop", "item_kinds": ["function"]}),
        json!({"kind": "external_dependency_scope", "dependency": "serde", "allowed_sources": ["shop"], "exact_sources": []}),
        json!({"kind": "forbidden_dependency", "source": "shop", "target": "other", "include_type_checking": false, "target_symbol": null, "allowed_sources": [], "source_match": "prefix", "target_match": "prefix", "target_kind": "module", "indirect": false, "source_symbol_only": false}),
        json!({"kind": "forbidden_construct", "source": "shop", "constructs": ["getattr"], "allowed_sources": [], "exact_sources": [], "allowed_type_ignores": [], "selector": {"receiver": "shop.obj", "role": "constructor", "member": null, "literal": null}}),
    ] {
        let mut rule = head.clone();
        rule.as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        let node = json!({
            "schema": NODE_SCHEMA, "id": "shop", "responsibilities": [],
            "forbidden_responsibilities": [], "rules": [rule]
        });
        let parsed = parse_node(node.to_string().as_bytes()).unwrap();
        let bytes = crate::serialize_node(&parsed).unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&bytes).unwrap(),
            node
        );
        assert_eq!(parse_node(&bytes).unwrap(), parsed);
    }
}

#[test]
fn directory_roundtrip_preserves_structure_rules() {
    let head = json!({
        "id": "rule", "rationale": "Keep direction.",
        "provenance": ["design.md"], "decided_by": "architect"
    });
    for fields in [
        json!({"kind": "complete_requires"}),
        json!({"kind": "complete_requires", "include_type_checking": false}),
        json!({"kind": "complete_requires", "include_type_checking": true}),
        json!({"kind": "sibling_isolation", "members": ["shop.a", "shop.b"]}),
        json!({"kind": "sibling_isolation", "members": ["shop.a", "shop.b"], "include_type_checking": true}),
        json!({"kind": "sibling_isolation", "members": ["shop.a", "shop.b"], "include_type_checking": false}),
        json!({"kind": "complete_assignment", "source": "shop"}),
        json!({"kind": "complete_external_scope", "source": "shop"}),
        json!({"kind": "root_layout", "root": "shop", "allowed_children": []}),
        json!({"kind": "layer_order", "layers": ["app", "data"]}),
        json!({"kind": "layer_order", "layers": ["app"], "components": ["shop"]}),
    ] {
        let mut rule = head.clone();
        rule.as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        let node = json!({
            "schema": NODE_SCHEMA, "id": "shop", "responsibilities": [],
            "forbidden_responsibilities": [], "rules": [rule]
        });
        let parsed = parse_node(node.to_string().as_bytes()).unwrap();
        let bytes = crate::serialize_node(&parsed).unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&bytes).unwrap(),
            node
        );
        assert_eq!(parse_node(&bytes).unwrap(), parsed);
    }
}

#[test]
fn structure_rule_fields_refuse_null_and_empty_when_not_in_the_grammar() {
    let node = json!({
        "schema": NODE_SCHEMA, "id": "shop", "responsibilities": [],
        "forbidden_responsibilities": [], "rules": [{
            "id": "rule", "kind": "complete_requires", "rationale": "Keep direction.",
            "provenance": ["design.md"], "decided_by": "architect",
            "include_type_checking": null
        }]
    });
    assert!(parse_node(node.to_string().as_bytes()).is_err());
    for components in [json!(null), json!([])] {
        let mut node = node.clone();
        node["rules"][0]["kind"] = json!("layer_order");
        node["rules"][0]
            .as_object_mut()
            .unwrap()
            .remove("include_type_checking");
        node["rules"][0]["layers"] = json!(["app"]);
        node["rules"][0]["components"] = components;
        assert!(parse_node(node.to_string().as_bytes()).is_err());
    }
}

#[test]
fn directory_roundtrip_preserves_cycle_rule_field_presence() {
    let rule = json!({
        "id": "cycles", "kind": "no_component_cycles", "rationale": "Keep direction.",
        "provenance": ["design.md"], "decided_by": "architect"
    });
    for (level, components) in [
        (None, None),
        (Some(json!(null)), Some(json!(null))),
        (Some(json!("component")), Some(json!(["shop"]))),
        (Some(json!("module")), None),
    ] {
        let mut rule = rule.clone();
        if let Some(value) = level {
            rule["level"] = value;
        }
        if let Some(value) = components {
            rule["components"] = value;
        }
        let node = json!({
            "schema": NODE_SCHEMA, "id": "shop", "responsibilities": [],
            "forbidden_responsibilities": [], "rules": [rule]
        });
        let parsed = parse_node(node.to_string().as_bytes()).unwrap();
        let bytes = crate::serialize_node(&parsed).unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&bytes).unwrap(),
            node
        );
        assert_eq!(parse_node(&bytes).unwrap(), parsed);
    }
}

#[test]
fn directory_roundtrip_preserves_interface_boundary_field_presence() {
    let rule = json!({
        "id": "boundary", "kind": "interface_boundary", "rationale": "Keep the API.",
        "provenance": ["design.md"], "decided_by": "architect"
    });
    for (parameter, grants) in [
        (None, None),
        (Some(true), Some(json!([]))),
        (
            Some(false),
            Some(json!([{"source_module": "shop.api", "target_module": "shop.model"}])),
        ),
    ] {
        let mut rule = rule.clone();
        if let Some(value) = parameter {
            rule["include_type_checking"] = json!(value);
        }
        if let Some(value) = grants {
            rule["module_object_grants"] = value;
        }
        let node = json!({
            "schema": NODE_SCHEMA, "id": "shop", "responsibilities": [],
            "forbidden_responsibilities": [], "rules": [rule]
        });
        let parsed = parse_node(node.to_string().as_bytes()).unwrap();
        let bytes = crate::serialize_node(&parsed).unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&bytes).unwrap(),
            node
        );
        assert_eq!(parse_node(&bytes).unwrap(), parsed);
    }
}

#[test]
fn node_keeps_presence_before_normalization() {
    let mut node = json!({
        "schema": NODE_SCHEMA, "id": "shop", "responsibilities": [],
        "forbidden_responsibilities": [],
        "requires": [
            {"component": "payments", "rationale": "Charge orders."},
            {"component": "delivery", "rationale": "Deliver orders.", "through": []}
        ]
    });
    let absent = parse_node(node.to_string().as_bytes()).unwrap();
    node["rules"] = json!([]);
    node["public"] = json!(null);
    node["declarations"] = json!(null);
    let present = parse_node(node.to_string().as_bytes()).unwrap();
    use crate::FieldPresence::{Missing, Null, Value};
    assert_eq!(*absent.presence().rules(), Missing);
    assert_eq!(*present.presence().rules(), Value);
    assert_eq!(*absent.presence().public(), Missing);
    assert_eq!(*present.presence().public(), Null);
    assert_eq!(*present.presence().declarations(), Null);
    assert_eq!(*present.presence().requirements()[0].through(), Missing);
    assert_eq!(*present.presence().requirements()[1].through(), Value);
}

#[test]
fn node_keeps_null_and_empty_optional_values() {
    let node = json!({
        "schema": NODE_SCHEMA, "id": "shop", "responsibilities": [],
        "forbidden_responsibilities": [], "layer": null, "planned": [],
        "requires": null, "scan": {"language": "typescript", "roots": ["src"],
            "namespace": "shop", "tsconfig": "tsconfig.json"},
        "decided_by": null
    });
    let parsed = parse_node(node.to_string().as_bytes()).unwrap();
    use crate::FieldPresence::{Missing, Null, Value};
    let presence = parsed.presence();
    assert_eq!(*presence.layer(), Null);
    assert_eq!(*presence.planned(), Value);
    assert_eq!(*presence.requires(), Null);
    assert_eq!(*presence.scan(), Value);
    assert_eq!(*presence.scan_tsconfig(), Value);
    assert_eq!(*presence.decided_by(), Null);
    assert_eq!(*presence.rules(), Missing);
    assert!(presence.requirements().is_empty());
    let bytes = crate::serialize_node(&parsed).unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&bytes).unwrap(),
        node
    );
    assert_eq!(parse_node(&bytes).unwrap(), parsed);
}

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
