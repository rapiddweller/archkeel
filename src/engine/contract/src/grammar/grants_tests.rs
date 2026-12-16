// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Unit tests for narrowed grant `type_bindings` (F4).

use std::collections::BTreeSet;

use serde_json::{json, Value};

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

fn rich_provider_types() -> Value {
    json!([
        {"kind": "opaque", "name": "Input", "binding": "app.provider:Input"},
        {
            "kind": "record",
            "name": "Output",
            "binding": "app.provider:Output",
            "fields": [
                {"name": "detail", "type": {"list": "Detail"}},
                {"name": "node", "type": "Node"}
            ]
        },
        {
            "kind": "record",
            "name": "Detail",
            "binding": "app.provider:Detail",
            "fields": [{"name": "label", "type": "text", "omittable": true}],
            "methods": [{
                "name": "meta",
                "binding": "app.provider.detail:meta",
                "signature": {"parameters": [], "returns": "Meta"}
            }]
        },
        {"kind": "opaque", "name": "Meta", "binding": "app.provider:Meta"},
        {
            "kind": "record",
            "name": "Node",
            "binding": "app.provider:Node",
            "fields": [{"name": "next", "type": {"optional": "Node"}}]
        },
        {
            "kind": "enumeration",
            "name": "ErrInfo",
            "binding": "app.provider:ErrInfo",
            "values": [
                "Empty",
                {"name": "Detailed", "fields": [{"name": "payload", "type": "Payload"}]}
            ]
        },
        {"kind": "opaque", "name": "Payload", "binding": "app.provider:Payload"},
        {
            "kind": "record",
            "name": "UnboundWrapper",
            "fields": [{"name": "deep", "type": "Deep"}]
        },
        {"kind": "opaque", "name": "Deep", "binding": "app.provider:Deep"},
        {"kind": "opaque", "name": "OtherOutput", "binding": "app.provider:OtherOutput"},
        {
            "kind": "record",
            "name": "UsedByGrant",
            "binding": "app.provider:UsedByGrant",
            "fields": [{"name": "extra", "type": "UsedTransitive"}]
        },
        {"kind": "opaque", "name": "UsedTransitive", "binding": "app.provider:UsedTransitive"},
        {"kind": "opaque", "name": "SecretType", "binding": "app.provider:SecretType"},
        {
            "kind": "opaque",
            "name": "FutureType",
            "binding": "app.provider:FutureType",
            "lifecycle": "planned"
        }
    ])
}

fn rich_provider() -> Value {
    let mut provider = node("provider");
    provider["requires"] =
        json!([{"component": "other", "rationale": "Name foreign type.", "through": []}]);
    provider["provides"] = json!([{
        "id": "api",
        "operations": [
            {
                "name": "op1",
                "binding": "app.provider:op1",
                "signature": {
                    "parameters": [
                        {"name": "req", "type": "Input"},
                        {"name": "foreign", "type": "other.Foreign"},
                        {"name": "wrapper", "type": "UnboundWrapper"}
                    ],
                    "returns": {"optional": "provider.Output"}
                },
                "errors": ["ErrInfo"]
            },
            {
                "name": "op2",
                "binding": "app.provider:op2",
                "signature": {"parameters": [], "returns": "OtherOutput"}
            },
            {
                "name": "unsigned_op",
                "binding": "app.provider:unsigned_op"
            }
        ]
    }]);
    provider["types"] = rich_provider_types();
    provider["constants"] = json!([
        {"name": "LIMIT", "type": "integer", "binding": "app.provider:LIMIT"},
        {
            "name": "FUTURE_LIMIT",
            "type": "integer",
            "binding": "app.provider:FUTURE_LIMIT",
            "lifecycle": "planned"
        }
    ]);
    provider["modules"] = json!(["app.provider"]);
    provider
}

fn foreign_component() -> Value {
    let mut other = node("other");
    other["types"] = json!([{"kind": "opaque", "name": "Foreign", "binding": "app.other:Foreign"}]);
    other
}

#[test]
fn the_serialized_grant_omits_required_unless_the_contract_requires_it() {
    let mut consumer = node("consumer");
    consumer["requires"] =
        json!([{"component": "provider", "rationale": "Call op1.", "through": ["api.op1"]}]);
    for required in [false, true] {
        if required {
            consumer["requires"][0]["obligation"] = json!("required");
        }
        let built = tree(&[
            ("", consumer.clone()),
            ("provider", rich_provider()),
            ("other", foreign_component()),
        ])
        .unwrap();
        let value =
            serde_json::to_value(requirement_of(built.root(), "consumer", "provider")).unwrap();
        assert_eq!(
            value.get("required"),
            required.then_some(&Value::Bool(true))
        );
    }
}

#[test]
fn f4_op_grant_narrows_type_bindings_to_signature_and_transitive_types_only() {
    let mut consumer = node("consumer");
    consumer["requires"] = json!([{
        "component": "provider",
        "rationale": "Call op1 only.",
        "through": ["api.op1"]
    }]);
    let built = tree(&[
        ("", node("root")),
        ("other", foreign_component()),
        ("provider", rich_provider()),
        ("consumer", consumer),
    ])
    .expect("tree assembles");

    let req = requirement_of(built.comparison(), "consumer", "provider");
    assert_eq!(req.through().len(), 1);
    assert_eq!(req.through()[0].as_text(), "app.provider:op1");
    assert_eq!(req.granted_operations(), &["api.op1"]);
    assert_eq!(
        req.type_bindings(),
        &[
            "app.provider:Input",
            "app.provider:Output",
            "app.provider:Detail",
            "app.provider:Meta",
            "app.provider:Node",
            "app.provider:ErrInfo",
            "app.provider:Payload",
            "app.provider:Deep",
        ]
    );
    // Negative controls: unrelated types, ungranted op types, planned types, constants, and foreign types are excluded.
    let selectors: BTreeSet<&str> = req.effective_selectors().collect();
    for forbidden in [
        "app.provider:op2",
        "app.provider:OtherOutput",
        "app.provider:UsedByGrant",
        "app.provider:UsedTransitive",
        "app.provider:SecretType",
        "app.provider:FutureType",
        "app.provider:LIMIT",
        "app.provider:FUTURE_LIMIT",
        "app.other:Foreign",
        "app.provider",
    ] {
        assert!(
            !selectors.contains(forbidden),
            "forbidden selector leaked into grant: {forbidden}"
        );
    }

    // Provider Component.public keeps operations, active types, active constants, and modules.
    let provider_comp = built
        .comparison()
        .components()
        .iter()
        .find(|c| c.id().as_text() == "provider")
        .unwrap();
    let public: BTreeSet<&str> = provider_comp
        .public()
        .as_ref()
        .unwrap()
        .iter()
        .map(|s| s.as_text())
        .collect();
    assert!(public.contains("app.provider:LIMIT"));
    assert!(public.contains("app.provider:SecretType"));
    assert!(public.contains("app.provider"));
    assert!(!public.contains("app.provider:FutureType"));
    assert!(!public.contains("app.provider:FUTURE_LIMIT"));
}

#[test]
fn f4_op_grant_with_uses_unions_signature_and_uses_types_without_unrelated_items() {
    let mut consumer = node("consumer");
    consumer["requires"] = json!([{
        "component": "provider",
        "rationale": "Call op2 and read UsedByGrant.extra.",
        "through": ["api.op2"],
        "uses": [{"type": "UsedByGrant", "members": ["extra"]}]
    }]);
    let built = tree(&[
        ("", node("root")),
        ("other", foreign_component()),
        ("provider", rich_provider()),
        ("consumer", consumer),
    ])
    .expect("tree assembles");

    let req = requirement_of(built.comparison(), "consumer", "provider");
    assert_eq!(
        req.type_bindings(),
        &[
            "app.provider:OtherOutput",
            "app.provider:UsedByGrant",
            "app.provider:UsedTransitive",
        ]
    );
    assert!(!req.type_bindings().iter().any(|b| b.contains("SecretType")));
    assert!(!req.type_bindings().iter().any(|b| b.contains("LIMIT")));
}

#[test]
fn f4_unsigned_op_grant_without_uses_attaches_no_type_or_constant_bindings() {
    let mut consumer = node("consumer");
    consumer["requires"] = json!([{
        "component": "provider",
        "rationale": "Call unsigned_op only.",
        "through": ["api.unsigned_op"]
    }]);
    let built = tree(&[
        ("", node("root")),
        ("other", foreign_component()),
        ("provider", rich_provider()),
        ("consumer", consumer),
    ])
    .expect("tree assembles");

    let req = requirement_of(built.comparison(), "consumer", "provider");
    assert_eq!(req.through().len(), 1);
    assert_eq!(req.through()[0].as_text(), "app.provider:unsigned_op");
    assert!(
        req.type_bindings().is_empty(),
        "unsigned op without uses must not pull unrelated types/constants: {:?}",
        req.type_bindings()
    );
}

#[test]
fn f4_type_only_grant_semantics_with_uses_without_uses_and_with_modules() {
    // 1. through: [] + uses (both member-list and empty-members for opaque type) -> strictly narrowed.
    let mut with_uses = node("with-uses");
    with_uses["requires"] = json!([{
        "component": "provider",
        "rationale": "Use UsedByGrant and pass Input explicitly.",
        "through": [],
        "uses": [
            {"type": "UsedByGrant", "members": ["extra"]},
            {"type": "Input", "members": []}
        ]
    }]);

    // 2. through: [] without uses and without modules -> empty type_bindings (dropped: zero blanket grants).
    let mut pure_type_only = node("pure-type-only");
    pure_type_only["requires"] = json!([{
        "component": "provider",
        "rationale": "Omit explicit uses and operations.",
        "through": []
    }]);

    // 3. through: [] + modules -> module port grant only, type_bindings empty.
    let mut module_port = node("module-port");
    module_port["requires"] = json!([{
        "component": "provider",
        "rationale": "Import module port.",
        "through": [],
        "modules": ["app.provider"]
    }]);

    let built = tree(&[
        ("", node("root")),
        ("other", foreign_component()),
        ("provider", rich_provider()),
        ("with-uses", with_uses),
        ("pure-type-only", pure_type_only),
        ("module-port", module_port),
    ])
    .expect("tree assembles");

    let r_uses = requirement_of(built.comparison(), "with-uses", "provider");
    assert!(r_uses.through().is_empty());
    assert_eq!(
        r_uses.type_bindings(),
        &[
            "app.provider:Input",
            "app.provider:UsedByGrant",
            "app.provider:UsedTransitive"
        ]
    );
    assert!(!r_uses
        .type_bindings()
        .iter()
        .any(|b| b == "app.provider:SecretType"));

    // Negative control (P0-1): through: [] without uses and without modules permits ZERO types (even opaque).
    let pure_reqs = built
        .comparison()
        .components()
        .iter()
        .find(|c| c.id().as_text() == "pure-type-only")
        .expect("pure-type-only")
        .requires()
        .as_deref()
        .unwrap_or(&[]);
    assert!(
        pure_reqs
            .iter()
            .all(|r| r.component().as_text() != "provider"),
        "type-only grant without uses or modules must never blanket-grant types: {pure_reqs:?}"
    );

    let r_mod = requirement_of(built.comparison(), "module-port", "provider");
    assert_eq!(r_mod.through().len(), 1);
    assert_eq!(r_mod.through()[0].as_text(), "app.provider");
    assert!(r_mod.type_bindings().is_empty());
}

#[test]
fn f4_type_only_grant_without_uses_never_blanket_grants_structured_types() {
    let mut provider = node("provider");
    provider["types"] = json!([
        {
            "kind": "record",
            "name": "Row",
            "binding": "app.provider:Row",
            "fields": [{"name": "id", "type": "integer"}]
        },
        {
            "kind": "enumeration",
            "name": "State",
            "binding": "app.provider:State",
            "values": ["Open", "Closed"]
        }
    ]);
    let mut consumer = node("consumer");
    consumer["requires"] = json!([{
        "component": "provider",
        "rationale": "Attempt omitted uses on structured provider.",
        "through": []
    }]);
    let built = tree(&[
        ("", node("root")),
        ("provider", provider),
        ("consumer", consumer),
    ])
    .expect("tree assembles");

    let reqs = built
        .comparison()
        .components()
        .iter()
        .find(|c| c.id().as_text() == "consumer")
        .expect("consumer")
        .requires()
        .as_deref()
        .unwrap_or(&[]);
    assert!(
        reqs.iter().all(|r| r.component().as_text() != "provider"),
        "type-only grant without uses must not blanket-grant record/enumeration types: {:?}",
        reqs
    );
}

#[test]
fn constant_grants_project_one_active_binding_without_widening() {
    let mut provider = rich_provider();
    provider["constants"] = json!([
        {"name": "LIMIT", "type": "SecretType", "binding": "app.provider:LIMIT"},
        {"name": "OTHER", "type": "integer", "binding": "app.provider:OTHER"},
        {"name": "UNBOUND", "type": "integer"},
        {"name": "FUTURE", "type": "integer", "binding": "app.provider:FUTURE", "lifecycle": "planned"}
    ]);
    let tree_with = |names: Value, provider: Value| {
        let mut consumer = node("consumer");
        consumer["requires"] = json!([{
            "component": "provider", "rationale": "Read one limit.", "through": [], "constants": names
        }]);
        tree(&[
            ("", node("root")),
            ("other", foreign_component()),
            ("provider", provider),
            ("consumer", consumer),
        ])
    };
    let built = tree_with(json!(["LIMIT"]), provider.clone()).expect("bound constant");
    let grant = requirement_of(built.comparison(), "consumer", "provider");
    let ports: Vec<_> = grant.through().iter().map(|port| port.as_text()).collect();
    assert_eq!(ports, ["app.provider:LIMIT"]);
    assert_eq!(grant.constant_bindings(), &["app.provider:LIMIT"]);
    assert!(grant.operation_and_module_ports().next().is_none());
    assert!(grant.granted_operations().is_empty());
    assert!(grant.type_bindings().is_empty());
    for name in ["MISSING", "UNBOUND", "FUTURE", "app.provider:LIMIT"] {
        let error = tree_with(json!([name]), provider.clone()).expect_err(name);
        assert!(error.to_string().contains(name), "{error}");
    }
    for invalid in [json!(["LIMIT", "LIMIT"]), json!([]), Value::Null] {
        assert!(tree_with(invalid, provider.clone()).is_err());
    }
    provider["lifecycle"] = json!("planned");
    assert!(tree_with(json!(["LIMIT"]), provider).is_err());
}

#[test]
fn an_alias_needs_an_explicit_grant_and_exposes_no_members() {
    let mut provider = node("provider");
    provider["types"] = json!([{"kind":"alias","name":"Item","binding":"app.provider:Item"}]);
    provider["provides"] = json!([{"id":"api","operations":[{
        "name":"read","binding":"app.provider:read","signature":{"parameters":[],"returns":"Item"}
    }]}]);
    let build = |selector, uses: Option<Value>| {
        let mut consumer = node("consumer");
        consumer["requires"] =
            json!([{"component":"provider","rationale":"Read.","through":[selector]}]);
        if let Some(members) = uses {
            consumer["requires"][0]["uses"] = json!([{"type":"Item","members":members}]);
        }
        tree(&[
            ("", node("root")),
            ("provider", provider.clone()),
            ("consumer", consumer),
        ])
    };
    for selector in ["api.read", "api"] {
        let inferred = build(selector, None).unwrap();
        let grant = requirement_of(inferred.comparison(), "consumer", "provider");
        assert!(grant.type_bindings().is_empty());
        let explicit = build(selector, Some(json!([]))).unwrap();
        let grant = requirement_of(explicit.comparison(), "consumer", "provider");
        assert_eq!(grant.type_bindings(), &["app.provider:Item"]);
        let err = build(selector, Some(json!(["value"]))).unwrap_err();
        assert!(err.to_string().contains("SM15"));
    }
}
