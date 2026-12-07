// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::{parse_node, NODE_SCHEMA};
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
    assert_eq!(serde_json::to_value(&original).unwrap(), node);
    let bytes = crate::serialize_node(&original).unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&bytes).unwrap(),
        node
    );
    let roundtrip = parse_node(&bytes).unwrap();
    assert_eq!(roundtrip, original);
}

#[test]
fn directory_serialization_keeps_uml_declarations() {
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
    assert_eq!(serde_json::to_value(&parsed).unwrap(), node);
    let bytes = crate::serialize_node(&parsed).unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&bytes).unwrap(),
        node
    );
    assert_eq!(parse_node(&bytes).unwrap(), parsed);
}

#[test]
fn directory_roundtrip_preserves_nested_uml_presence() {
    let node = json!({
        "schema": NODE_SCHEMA, "id": "shop", "responsibilities": [],
        "forbidden_responsibilities": [], "declarations": {"uml": {
            "schema_version": "1.3.0",
            "entities": [{
                "id": "thing", "kind": "class", "qualified_name": "shop.Thing",
                "language": "python", "parent_id": null,
                "visibility": {"spelling": null},
                "signature": {"parameters": [{"name": "x", "annotation": null,
                    "default": null, "default_known": false}], "returns": null},
                "annotation": null, "modifiers": [], "responsibilities": [],
                "evidence_ids": [], "provenance": ["design.md"], "record_ids": [],
                "definition_contexts": [], "initializer": null, "file_path": null
            }],
            "relationships": [{
                "id": "relation", "kind": "references", "source_id": "thing",
                "target_id": null, "expression": null, "candidate_ids": [],
                "evidence_ids": [], "provenance": [], "record_ids": [],
                "candidate_count": null, "candidates_truncated": false,
                "reason": null, "through": [], "decided_by": null
            }],
            "scopes": [{"scope_id": "thing", "mode": "open", "rationale": "Open.",
                "provenance": ["design.md"], "entity_kinds": [], "relationship_kinds": []}]
        }}
    });
    let parsed = parse_node(node.to_string().as_bytes()).unwrap();
    assert_eq!(serde_json::to_value(&parsed).unwrap(), node);
    let bytes = crate::serialize_node(&parsed).unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&bytes).unwrap(),
        node
    );
    assert_eq!(parse_node(&bytes).unwrap(), parsed);
}

#[test]
fn directory_rejects_invalid_nested_uml() {
    for uml in [
        json!({"schema_version": "1.3.0", "entities": null}),
        json!({"schema_version": "1.3.0", "entities": [{
            "id": "thing", "kind": "class", "qualified_name": "shop.Thing",
            "language": "python", "visibility": null
        }]}),
        json!({"schema_version": "1.3.0", "entities": [], "unknown": []}),
    ] {
        let node = json!({
            "schema": NODE_SCHEMA, "id": "shop", "responsibilities": [],
            "forbidden_responsibilities": [], "declarations": {"uml": uml}
        });
        assert!(parse_node(node.to_string().as_bytes()).is_err());
    }
}

// Each optional UML field with values that a roundtrip must keep.
fn uml_optional_fields() -> Vec<(&'static str, &'static str, Vec<serde_json::Value>)> {
    let mut fields = vec![
        ("entities", "parent_id", vec![json!(null), json!("parent")]),
        (
            "entities",
            "visibility",
            vec![
                json!({}),
                json!({"kind": "public", "basis": "declared", "spelling": "Thing"}),
            ],
        ),
        (
            "entities",
            "signature",
            vec![
                json!(null),
                json!({}),
                json!({"parameters": [], "returns": "int"}),
            ],
        ),
        ("entities", "annotation", vec![json!(null), json!("int")]),
        ("entities", "modifiers", vec![json!([]), json!(["static"])]),
        ("entities", "presence", vec![json!("defined")]),
        (
            "entities",
            "responsibilities",
            vec![json!([]), json!(["Own it."])],
        ),
        (
            "entities",
            "evidence_ids",
            vec![json!([]), json!(["evidence"])],
        ),
        (
            "entities",
            "provenance",
            vec![json!([]), json!(["design.md"])],
        ),
        ("entities", "record_ids", vec![json!([]), json!(["record"])]),
        (
            "entities",
            "definition_contexts",
            vec![
                json!([]),
                json!([{"kind": "if", "branch": "body", "evidence_ids": []}]),
            ],
        ),
        ("entities", "initializer", vec![json!(null), json!("1")]),
        (
            "entities",
            "file_path",
            vec![json!(null), json!("src/a.py")],
        ),
    ];
    fields.extend(uml_optional_link_fields());
    fields
}

// The optional relationship and scope fields of a UML declaration.
fn uml_optional_link_fields() -> Vec<(&'static str, &'static str, Vec<serde_json::Value>)> {
    vec![
        (
            "relationships",
            "target_id",
            vec![json!(null), json!("thing")],
        ),
        ("relationships", "resolution", vec![json!("resolved")]),
        (
            "relationships",
            "candidate_ids",
            vec![json!([]), json!(["thing"])],
        ),
        (
            "relationships",
            "expression",
            vec![json!(null), json!("thing")],
        ),
        (
            "relationships",
            "evidence_ids",
            vec![json!([]), json!(["evidence"])],
        ),
        (
            "relationships",
            "provenance",
            vec![json!([]), json!(["design.md"])],
        ),
        (
            "relationships",
            "record_ids",
            vec![json!([]), json!(["record"])],
        ),
        (
            "relationships",
            "candidate_count",
            vec![json!(null), json!(0)],
        ),
        (
            "relationships",
            "candidates_truncated",
            vec![json!(false), json!(true)],
        ),
        (
            "relationships",
            "reason",
            vec![json!(null), json!("reason")],
        ),
        (
            "relationships",
            "through",
            vec![json!([]), json!(["shop.api"])],
        ),
        (
            "relationships",
            "decided_by",
            vec![json!(null), json!("architect")],
        ),
        ("scopes", "entity_kinds", vec![json!([]), json!(["class"])]),
        (
            "scopes",
            "relationship_kinds",
            vec![json!([]), json!(["references"])],
        ),
    ]
}

#[test]
fn directory_roundtrip_preserves_each_uml_optional_field() {
    let node = json!({
        "schema": NODE_SCHEMA, "id": "shop", "responsibilities": [],
        "forbidden_responsibilities": [], "declarations": {"uml": {
            "schema_version": "1.3.0", "entities": [{
                "id": "thing", "kind": "class", "qualified_name": "shop.Thing",
                "language": "python"
            }],
            "relationships": [{"id": "rel", "kind": "references", "source_id": "thing"}],
            "scopes": [{"scope_id": "thing", "mode": "open", "rationale": "Open.",
                "provenance": ["design.md"]}]
        }}
    });
    for (group, field, values) in uml_optional_fields() {
        for value in values {
            let mut input = node.clone();
            input["declarations"]["uml"][group][0][field] = value;
            let original = parse_node(input.to_string().as_bytes()).unwrap();
            let output = crate::serialize_node(&original).unwrap();
            assert_eq!(
                serde_json::from_slice::<serde_json::Value>(&output).unwrap(),
                input,
                "{group}.{field}"
            );
            assert_eq!(parse_node(&output).unwrap(), original);
        }
    }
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
        json!({"trojan_horse_reach": [{"id": "reach", "module": "shop", "trojan_horse": "eval",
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
fn a_v6_declaration_with_a_removed_word_is_refused_by_name() {
    // AD-3426: the removed premise and the removed spellings are refused by name in a marker-6 node too.
    let premise = json!({"premises": [{"id": "RUST-FACTS", "name": "rust_type_reach",
        "rationale": "The fixture builds.", "provenance": ["design.md"]}]});
    let spelling = json!({"door_reach": [{"id": "reach", "module": "shop", "trojan_horse": "eval",
        "line": 1, "loads": [], "covers": [], "changes": [], "user_code": false,
        "rationale": "Bound the site.", "provenance": ["design.md"]}]});
    for (declarations, word) in [(premise, "rust_type_reach"), (spelling, "door_reach")] {
        let node = json!({"schema": NODE_SCHEMA, "id": "shop", "responsibilities": [],
            "forbidden_responsibilities": [], "declarations": declarations});
        let error = parse_node(node.to_string().as_bytes()).expect_err("the word is removed");
        let message = format!("{error:?}");
        assert!(
            message.contains(word) && message.contains("AD-3426"),
            "{message}"
        );
    }
}
