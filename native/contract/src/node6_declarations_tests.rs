// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Unit tests for typed marker-6 declaration projections (F2): `grant.uses`, `grant.obligation`,
//! `declared_types()`, and `declared_constants()`, while keeping unenforced S8/X9 holds honest.

use std::collections::BTreeSet;

use serde_json::json;

use crate::model::Lifecycle;
use crate::node6_declarations::{
    DeclaredConstant, DeclaredField, DeclaredTypeKind, DeclaredTypeSpec, DeclaredVariant, MemberUse,
};
use crate::node6_signatures::{DeclaredParameter, DeclaredSignature, DeclaredType};
use crate::testing::{node, tree};

fn requirement_of<'a>(
    contract: &'a crate::Contract,
    consumer: &str,
    provider: &str,
) -> &'a crate::model::Requirement {
    contract
        .components()
        .iter()
        .find(|c| c.id().as_text() == consumer)
        .expect("consumer component")
        .requires()
        .as_ref()
        .expect("consumer requires")
        .iter()
        .find(|r| r.component().as_text() == provider)
        .expect("provider requirement")
}

fn f2_fixture_tree() -> crate::policy::ContractTree {
    let mut provider = node("provider");
    provider["provides"] = json!([{
        "id": "api",
        "operations": [{"name": "run", "binding": "app.provider:run"}]
    }]);
    provider["types"] = json!([
        {
            "kind": "record",
            "name": "Order",
            "binding": "app.provider:Order",
            "fields": [
                {"name": "id", "type": "text"},
                {"name": "note", "type": {"optional": "text"}, "omittable": true}
            ],
            "methods": [{
                "name": "total",
                "binding": "app.provider.order:total",
                "async": true,
                "signature": {
                    "parameters": [{"name": "tax", "type": "number", "omittable": true}],
                    "returns": "number"
                }
            }]
        },
        {
            "kind": "enumeration",
            "name": "Status",
            "binding": "app.provider:Status",
            "values": [
                "Open",
                {"name": "Failed", "fields": [{"name": "reason", "type": "text"}]}
            ]
        },
        {"kind": "opaque", "name": "Token", "lifecycle": "planned"},
        {"kind": "record", "name": "UnboundNote", "fields": [{"name": "body", "type": "text"}]}
    ]);
    provider["constants"] = json!([
        {"name": "MAX_ITEMS", "type": "integer", "binding": "app.provider:MAX_ITEMS"},
        {"name": "PLANNED_FLAG", "type": "bool", "lifecycle": "planned"}
    ]);

    let mut required_consumer = node("required-consumer");
    required_consumer["requires"] = json!([{
        "component": "provider",
        "rationale": "Must call run and inspect Order and UnboundNote.",
        "through": ["api.run"],
        "obligation": "required",
        "uses": [
            {"type": "Order", "members": ["id", "total"]},
            {"type": "UnboundNote", "members": ["body"]}
        ]
    }]);

    let mut plain_consumer = node("plain-consumer");
    plain_consumer["requires"] = json!([{
        "component": "provider",
        "rationale": "Optional call to run.",
        "through": ["api.run"]
    }]);

    tree(&[
        ("", node("root")),
        ("provider", provider),
        ("required-consumer", required_consumer),
        ("plain-consumer", plain_consumer),
    ])
    .expect("tree assembles")
}

#[test]
fn f2_projects_grant_uses_and_obligation_onto_requirement() {
    let built = f2_fixture_tree();
    let req = requirement_of(built.comparison(), "required-consumer", "provider");
    assert!(*req.required());
    assert_eq!(
        req.uses(),
        &[
            MemberUse {
                type_name: "Order".to_owned(),
                type_binding: Some("app.provider:Order".to_owned()),
                members: vec!["id".to_owned(), "total".to_owned()],
            },
            MemberUse {
                type_name: "UnboundNote".to_owned(),
                type_binding: None,
                members: vec!["body".to_owned()],
            },
        ]
    );
    let plain = requirement_of(built.comparison(), "plain-consumer", "provider");
    assert!(!*plain.required());
    assert!(plain.uses().is_empty());
    // Serialization compatibility: empty `uses` and `required: false` are omitted.
    let plain_json = serde_json::to_value(plain).unwrap();
    assert!(plain_json.get("uses").is_none(), "{plain_json}");
    assert!(plain_json.get("required").is_none(), "{plain_json}");
    let req_json = serde_json::to_value(req).unwrap();
    assert_eq!(req_json["required"], json!(true));
    assert_eq!(req_json["uses"][0]["type_name"], json!("Order"));
    assert_eq!(
        req_json["uses"][0]["type_binding"],
        json!("app.provider:Order")
    );
    assert!(req_json["uses"][1].get("type_binding").is_none());
}

#[test]
fn f2_projects_declared_types() {
    let built = f2_fixture_tree();
    assert_eq!(built.declared_types(), built.comparison().declared_types());
    assert_eq!(
        built.comparison().declared_types(),
        &[
            DeclaredTypeSpec {
                component: "provider".to_owned(),
                name: "Order".to_owned(),
                binding: Some("app.provider:Order".to_owned()),
                kind: DeclaredTypeKind::Record,
                fields: vec![
                    DeclaredField {
                        name: "id".to_owned(),
                        ty: DeclaredType::Name("text".to_owned()),
                        omittable: false,
                    },
                    DeclaredField {
                        name: "note".to_owned(),
                        ty: DeclaredType::Optional(Box::new(DeclaredType::Name("text".to_owned()))),
                        omittable: true,
                    },
                ],
                variants: Vec::new(),
                methods: vec![DeclaredSignature {
                    component: "provider".to_owned(),
                    operation: "Order.total".to_owned(),
                    binding: Some("app.provider.order:total".to_owned()),
                    parameters: vec![DeclaredParameter {
                        name: "tax".to_owned(),
                        ty: DeclaredType::Name("number".to_owned()),
                        omittable: true,
                    }],
                    returns: DeclaredType::Name("number".to_owned()),
                    is_async: true,
                }],
                lifecycle: None,
            },
            DeclaredTypeSpec {
                component: "provider".to_owned(),
                name: "Status".to_owned(),
                binding: Some("app.provider:Status".to_owned()),
                kind: DeclaredTypeKind::Enumeration,
                fields: Vec::new(),
                variants: vec![
                    DeclaredVariant {
                        name: "Open".to_owned(),
                        fields: Vec::new(),
                    },
                    DeclaredVariant {
                        name: "Failed".to_owned(),
                        fields: vec![DeclaredField {
                            name: "reason".to_owned(),
                            ty: DeclaredType::Name("text".to_owned()),
                            omittable: false,
                        }],
                    },
                ],
                methods: Vec::new(),
                lifecycle: None,
            },
            DeclaredTypeSpec {
                component: "provider".to_owned(),
                name: "Token".to_owned(),
                binding: None,
                kind: DeclaredTypeKind::Opaque,
                fields: Vec::new(),
                variants: Vec::new(),
                methods: Vec::new(),
                lifecycle: Some(Lifecycle::Planned),
            },
            DeclaredTypeSpec {
                component: "provider".to_owned(),
                name: "UnboundNote".to_owned(),
                binding: None,
                kind: DeclaredTypeKind::Record,
                fields: vec![DeclaredField {
                    name: "body".to_owned(),
                    ty: DeclaredType::Name("text".to_owned()),
                    omittable: false,
                }],
                variants: Vec::new(),
                methods: Vec::new(),
                lifecycle: None,
            },
        ]
    );
}

#[test]
fn f2_projects_declared_constants_and_keeps_holds_honest() {
    let built = f2_fixture_tree();
    assert_eq!(
        built.declared_constants(),
        built.comparison().declared_constants()
    );
    assert_eq!(
        built.comparison().declared_constants(),
        &[
            DeclaredConstant {
                component: "provider".to_owned(),
                name: "MAX_ITEMS".to_owned(),
                binding: Some("app.provider:MAX_ITEMS".to_owned()),
                ty: DeclaredType::Name("integer".to_owned()),
                lifecycle: None,
            },
            DeclaredConstant {
                component: "provider".to_owned(),
                name: "PLANNED_FLAG".to_owned(),
                binding: None,
                ty: DeclaredType::Name("bool".to_owned()),
                lifecycle: Some(Lifecycle::Planned),
            },
        ]
    );
    let capabilities: BTreeSet<&str> = built.holds().iter().map(|h| h.capability).collect();
    assert!(
        capabilities.contains("S8 member conformity"),
        "{capabilities:?}"
    );
    assert!(
        capabilities.contains("S8 constant type"),
        "{capabilities:?}"
    );
    assert!(capabilities.contains("X9 obligation"), "{capabilities:?}");
}
