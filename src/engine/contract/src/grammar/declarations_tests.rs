// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Unit tests for typed marker-6 declaration projections (F2): `grant.uses`, `grant.obligation`,
//! `declared_types()`, and `declared_constants()`, while keeping unenforced S8/X9 holds honest.

use std::collections::BTreeSet;

use serde_json::json;

use crate::grammar::declarations::{
    DeclaredConstant, DeclaredField, DeclaredTypeKind, DeclaredTypeSpec, DeclaredVariant, MemberUse,
};
use crate::grammar::signatures::{DeclaredParameter, DeclaredSignature, DeclaredType};
use crate::model::Lifecycle;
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

#[test]
fn transport_preserves_member_denials_and_rejects_ambiguous_grants() {
    let mut provider = node("provider");
    provider["types"] = json!([
        {"kind":"opaque","name":"Token","binding":"app.provider:Token"},
        {"kind":"record","name":"Row","binding":"app.provider:Row",
         "fields":[{"name":"token","type":"Token"}]},
        {"kind":"alias","name":"Link","binding":"app.provider:Link"},
        {"kind":"opaque","name":"Future","binding":"app.provider:Future","lifecycle":"planned"},
        {"kind":"opaque","name":"Unbound"},
        {"kind":"external","name":"Other","reference":"app.other:Other"}
    ]);
    provider["provides"] = json!([{"id":"read","operations":[],
        "uses":[{"type":"Row","members":["token"]}]}]);
    let build = |provider: &serde_json::Value, grant| {
        let mut consumer = node("consumer");
        consumer["requires"] = json!([grant]);
        tree(&[
            ("", node("root")),
            ("provider", provider.clone()),
            ("consumer", consumer),
        ])
    };
    let mut grant =
        json!({"component":"provider","rationale":"Pass rows.","through":[],"types":["Row"]});
    let built = build(&provider, grant.clone()).unwrap();
    let req = requirement_of(built.comparison(), "consumer", "provider");
    assert!(req.through().is_empty());
    assert_eq!(
        req.type_bindings(),
        &["app.provider:Token", "app.provider:Row"]
    );
    assert_eq!(req.uses().len(), 1);
    assert_eq!(req.uses()[0].type_name, "Row");
    assert!(req.uses()[0].members.is_empty());
    for bad in [
        json!([]),
        json!(null),
        json!(["Row", "Row"]),
        json!(["Missing"]),
        json!(["Unbound"]),
        json!(["Other"]),
        json!(["Future"]),
        json!(["Link"]),
    ] {
        grant["types"] = bad;
        assert!(build(&provider, grant.clone()).is_err(), "{grant}");
    }
    grant["types"] = json!(["Row"]);
    let mut ambiguous = provider.clone();
    ambiguous.as_object_mut().unwrap().remove("provides");
    ambiguous["types"][0]["binding"] = json!("app.provider:Row");
    assert!(build(&ambiguous, grant.clone()).is_err());
    let mut operation = provider.clone();
    operation["provides"] = json!([{"id":"read","operations":[
        {"name":"row","binding":"app.provider:Row"}]}]);
    grant["through"] = json!(["read"]);
    assert!(build(&operation, grant.clone()).is_err());
    assert!(build(&provider, grant.clone()).is_err());
    grant["through"] = json!([]);
    grant["uses"] = json!([{"type":"Row","members":["token"]}]);
    assert!(build(&provider, grant.clone()).is_err());
    grant["types"] = json!(["Token"]);
    let mixed = build(&provider, grant).unwrap();
    let req = requirement_of(mixed.comparison(), "consumer", "provider");
    assert_eq!(req.uses()[0].members, ["token"]);
    assert_eq!(req.uses()[1].type_name, "Token");
    assert!(req.uses()[1].members.is_empty());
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
                projection: false,
                type_name: "Order".to_owned(),
                type_binding: Some("app.provider:Order".to_owned()),
                members: vec!["id".to_owned(), "total".to_owned()],
            },
            MemberUse {
                projection: false,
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
    assert_eq!(
        built.comparison().signatures(),
        &[DeclaredSignature {
            component: "provider".to_owned(),
            operation: "Order.total".to_owned(),
            declaration: "types.Order.methods.total".to_owned(),
            binding: Some("app.provider.order:total".to_owned()),
            parameters: vec![DeclaredParameter {
                name: "tax".to_owned(),
                ty: DeclaredType::Name("number".to_owned()),
                omittable: true,
            }],
            returns: DeclaredType::Name("number".to_owned()),
            is_async: true,
            errors: Vec::new(),
        }]
    );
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
                methods: vec!["total".to_owned()],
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

#[test]
fn sm1_checks_names_within_each_enum_and_within_each_variant() {
    let build = |name: &str, second: &str| {
        let mut provider = node("provider");
        provider["types"] = json!([{
            "kind":"enumeration", "name":"Result", "values":[
                "Open", {"name":name, "fields":[
                    {"name":"reason","type":"text"}, {"name":second,"type":"integer"}
                ]}
            ]
        }]);
        tree(&[("", node("root")), ("provider", provider)])
    };
    build("Failed", "code").expect("distinct names");
    for (name, field, reason) in [
        ("Open", "code", "SM1 value \"Open\" repeats"),
        ("Failed", "reason", "SM1 variant field \"reason\" repeats"),
    ] {
        let error = build(name, field).unwrap_err().to_string();
        assert!(error.contains(reason), "{error}");
    }
}

#[test]
fn sm17_planned_components_cannot_publish_module_ports() {
    let mut provider = node("provider");
    provider["lifecycle"] = json!("planned");
    provider["types"] = json!([{"name":"Future","kind":"opaque","lifecycle":"planned"}]);
    let build = |item| tree(&[("", node("root")), ("provider", item)]);
    build(provider.clone()).expect("planned component with planned type");
    provider["modules"] = json!(["app.provider"]);
    let failure = build(provider.clone()).expect_err("planned module port");
    let reason = failure.to_string();
    assert!(
        reason.contains("SM17") && reason.contains("app.provider"),
        "{reason}"
    );
    provider.as_object_mut().unwrap().remove("lifecycle");
    build(provider).expect("implemented component may publish a module");
}

#[test]
fn planned_items_do_not_become_active_signature_checks() {
    let mut provider = node("provider");
    let method = json!({"name":"read","binding":"app.Page:read","signature":{"parameters":[],"returns":"text"}});
    provider["types"] =
        json!([{"name":"Page","kind":"opaque","binding":"app:Page","methods":[method]}]);
    provider["constants"] = json!([{"name":"LIMIT","binding":"app:LIMIT","type":"integer"}]);
    let build = |item| tree(&[("", node("root")), ("provider", item)]).expect("tree");
    assert_eq!(build(provider.clone()).signatures().len(), 1);
    let mut planned_method = provider.clone();
    planned_method["types"][0]["methods"][0]["lifecycle"] = json!("planned");
    assert!(build(planned_method).signatures().is_empty());
    let mut planned_type = provider.clone();
    planned_type["types"][0]["lifecycle"] = json!("planned");
    assert!(build(planned_type).signatures().is_empty());
    provider["lifecycle"] = json!("planned");
    let planned = build(provider);
    assert!(planned.signatures().is_empty());
    assert_eq!(
        planned.declared_types()[0].lifecycle,
        Some(Lifecycle::Planned)
    );
    assert_eq!(
        planned.declared_constants()[0].lifecycle,
        Some(Lifecycle::Planned)
    );
}

#[test]
fn planned_operations_and_methods_cannot_publish_or_grant_referenced_types() {
    let mut provider = node("provider");
    provider["provides"] = json!([{"id":"api","operations":[
        {"name":"later","binding":"app:later","lifecycle":"planned","signature":{"parameters":[],"returns":"Hidden"}},
        {"name":"now","binding":"app:now"}
    ]}]);
    provider["types"] = json!([
        {"kind":"opaque","name":"Hidden","binding":"app:Hidden"},
        {"kind":"opaque","name":"Page","binding":"app:Page","methods":[
            {"name":"read","lifecycle":"planned","binding":"app.Page:read","signature":{"parameters":[],"returns":"Hidden"}},
            {"name":"other","binding":"app.Page:other"}
        ]}
    ]);
    let mut consumer = node("consumer");
    consumer["requires"] = json!([{"component":"provider","rationale":"Use active entries.","through":["api.later","api.now"],
        "uses":[{"type":"Page","members":["read","other"]}]}]);
    let built = tree(&[("", consumer), ("provider", provider)]).expect("mixed tree");
    let contract = built.comparison();
    let grant = requirement_of(contract, "consumer", "provider");
    assert_eq!(grant.granted_operations(), &["api.now"]);
    assert_eq!(grant.type_bindings(), &["app:Page"]);
    assert_eq!(grant.uses()[0].members, ["other"]);
    let owner = &contract.components()[1];
    assert!(owner
        .public()
        .iter()
        .flatten()
        .all(|entry| entry.as_text() != "app:later"));
    assert!(owner
        .planned()
        .iter()
        .flatten()
        .any(|entry| entry.as_text() == "app:later"));
}

#[test]
fn an_unbound_item_inherits_its_component_lifecycle_hold() {
    let mut provider = node("provider");
    provider["lifecycle"] = json!("planned");
    provider["types"] = json!([{"kind":"opaque","name":"Row"}]);
    let build = |item| tree(&[("", node("root")), ("provider", item)]).expect("planned component");
    let inherited = build(provider.clone());
    provider["types"][0]["lifecycle"] = json!("planned");
    let explicit = build(provider);
    assert_eq!(inherited.holds(), explicit.holds());
    assert!(inherited
        .holds()
        .iter()
        .any(|hold| hold.field == "DataType.lifecycle" && hold.item == "Row"));
}
