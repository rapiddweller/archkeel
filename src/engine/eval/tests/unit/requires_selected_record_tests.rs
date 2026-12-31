// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::written_uses_tests::{evaluate_reply, order_reply};
use super::*;

fn push_python_order_fixture(
    reply: &mut Reply,
    attr_names: &[(&str, &str)],
    add_method: Option<&str>,
) {
    push_python_provider_symbols(reply);
    if let Some(Section::Symbols(list)) = reply
        .facts
        .sections
        .iter_mut()
        .find(|s| matches!(s, Section::Symbols(_)))
    {
        list.retain(|rec| rec.id.as_str() != "SYM-Order");
    }
    let mut order = make_py_class("SYM-Order", "Order", attr_names.to_vec());
    let child = make_py_class("SYM-Child", "Child", vec![("SYM-Child-secret", "secret")]);
    if let Some(mname) = add_method {
        if let SymbolFact::Class(data) = &mut order.data {
            if let Some(inv) = data
                .member_inventories
                .iter_mut()
                .find(|inv| inv.kind == MemberKind::Method)
            {
                inv.definition_ids.push(FactId::new("SYM-Order-method"));
            }
            data.source_member_owner_static = Some(true);
        }
        let mut method = CallableData::declared(
            Declared {
                module: ModuleName::new("app.provider"),
                package: PackageName::new("app"),
                name: mname.to_owned(),
                qualified_name: format!("app.provider.Order.{mname}"),
                parent: Some("SYM-Order".to_owned()),
                lexical_parent_id: Some(FactId::new("SYM-Order")),
                unique: true,
                visibility: vis("public", mname),
            },
            Some(archkeel_facts::vocab::MethodKind::Instance),
        );
        method.source_member_binding_static = Some(true);
        let method_rec = Record {
            id: FactId::new("SYM-Order-method"),
            evidence_class: EvidenceClass::Fact,
            area: Area::Source,
            title: format!("app.provider.Order.{mname}"),
            subjects: vec![format!("app.provider.Order.{mname}")],
            evidence_ids: vec![EvidenceId::new("EVD-FILE-p")],
            fact_ids: Vec::new(),
            data: SymbolFact::Method(method),
        };
        if let Some(Section::Symbols(list)) = reply
            .facts
            .sections
            .iter_mut()
            .find(|s| matches!(s, Section::Symbols(_)))
        {
            list.push(order);
            list.push(child);
            list.push(method_rec);
            return;
        }
    }
    if let Some(Section::Symbols(list)) = reply
        .facts
        .sections
        .iter_mut()
        .find(|s| matches!(s, Section::Symbols(_)))
    {
        list.push(order);
        list.push(child);
    }
}

fn selected_provider(p: &mut Value, include_methods: &[&str]) {
    let mut order = json!({
        "kind": "record",
        "name": "Order",
        "binding": "app.provider:Order",
        "open_fields": true,
        "fields": [
            {"name": "reference", "type": "text"},
            {"name": "count", "type": "integer"},
            {"name": "child", "type": "Child"}
        ]
    });
    if !include_methods.is_empty() {
        order["methods"] = json!(include_methods
            .iter()
            .map(|name| json!({"name": name}))
            .collect::<Vec<_>>());
    }
    p["types"] = json!([
        order,
        {
            "kind": "record",
            "name": "Child",
            "binding": "app.provider:Child",
            "fields": [{"name": "secret", "type": "text"}]
        }
    ]);
    if include_methods.contains(&"reference") {
        p.as_object_mut().unwrap().remove("provides");
    } else {
        p["provides"] = json!([{
            "id": "orders",
            "operations": [{"name": "get", "binding": "app.provider:get"}],
            "uses": [{"type": "Order", "members": ["reference"]}]
        }]);
    }
}

#[test]
fn selected_record_python_allows_granted_field_and_denies_ungranted_and_nested() {
    let uses_ref = json!([{
        "component": "provider",
        "rationale": "Billing reads only Order.reference.",
        "through": [],
        "uses": [{"type": "Order", "members": ["reference"]}]
    }]);
    let transport_only = json!([{
        "component": "provider",
        "rationale": "Transport Order without member access.",
        "through": [],
        "types": ["Order"]
    }]);
    let uses_child_field = json!([{
        "component": "provider",
        "rationale": "Read Order.child without granting Child.secret.",
        "through": [],
        "uses": [{"type": "Order", "members": ["child"]}]
    }]);

    let base_attrs = [
        ("SYM-Order-reference", "reference"),
        ("SYM-Order-count", "count"),
        ("SYM-Order-child", "child"),
    ];
    let extra_attrs = [
        ("SYM-Order-reference", "reference"),
        ("SYM-Order-count", "count"),
        ("SYM-Order-child", "child"),
        ("SYM-Order-extra", "extra"),
    ];

    for (grant, target, include_extra, expected) in [
        (&uses_ref, "Order.reference", true, "PASS"),
        (&uses_ref, "Order.count", false, "FAIL"),
        (&uses_ref, "Order.extra", true, "FAIL"),
        (&transport_only, "Order.reference", true, "FAIL"),
        (&transport_only, "Order.extra", true, "FAIL"),
        (&uses_child_field, "Child.secret", true, "FAIL"),
    ] {
        let out = evaluate_provider(
            Profile::Python,
            grant.clone(),
            false,
            |p| selected_provider(p, &[]),
            |reply| {
                let attrs = if include_extra {
                    &extra_attrs[..]
                } else {
                    &base_attrs[..]
                };
                push_python_order_fixture(reply, attrs, None);
                push_ref_edge(
                    reply,
                    "REF-field",
                    Some(&format!("app.provider.{target}")),
                    Status::Resolved,
                );
            },
        );
        assert_eq!(verdict(&out, "REQ").0, expected, "{target} {grant}");
    }
}

#[test]
fn selected_record_symbol_site_checks_field_vs_method_kind_and_collision() {
    // Field-only grant cannot authorize a method call of the same name.
    let field_only_call = evaluate_provider(
        Profile::Python,
        json!([{
            "component": "provider",
            "rationale": "Grant field reference only.",
            "through": [],
            "uses": [{"type": "Order", "members": ["reference"]}]
        }]),
        false,
        |p| selected_provider(p, &[]),
        |reply| {
            push_python_order_fixture(reply, &[("SYM-Order-count", "count")], Some("reference"));
            push_ref_edge(
                reply,
                "REF-call",
                Some("app.provider.Order.reference"),
                Status::Resolved,
            );
        },
    );
    assert_eq!(verdict(&field_only_call, "REQ").0, "FAIL");

    // Method-only grant cannot authorize reading an attribute of the same name.
    let method_only_attr = evaluate_provider(
        Profile::Python,
        json!([{
            "component": "provider",
            "rationale": "Grant method compute only.",
            "through": [],
            "uses": [{"type": "Order", "members": ["compute"]}]
        }]),
        false,
        |p| selected_provider(p, &["compute"]),
        |reply| {
            push_python_order_fixture(
                reply,
                &[
                    ("SYM-Order-reference", "reference"),
                    ("SYM-Order-compute-attr", "compute"),
                ],
                None,
            );
            push_ref_edge(
                reply,
                "REF-attr",
                Some("app.provider.Order.compute"),
                Status::Resolved,
            );
        },
    );
    assert_eq!(verdict(&method_only_attr, "REQ").0, "FAIL");

    // Both field and method declared with the same name -> Ambiguous -> UNKNOWN.
    let collision = evaluate_provider(
        Profile::Python,
        json!([{
            "component": "provider",
            "rationale": "Grant ambiguous member reference.",
            "through": [],
            "uses": [{"type": "Order", "members": ["reference"]}]
        }]),
        false,
        |p| selected_provider(p, &["reference"]),
        |reply| {
            push_python_order_fixture(reply, &[("SYM-Order-count", "count")], Some("reference"));
            push_ref_edge(
                reply,
                "REF-dual",
                Some("app.provider.Order.reference"),
                Status::Resolved,
            );
        },
    );
    assert_eq!(verdict(&collision, "REQ").0, "UNKNOWN");
}

#[test]
fn selected_record_method_grant_attr_collision_and_through_override() {
    // Positive method grant on a selected-fields record -> PASS.
    let method_grant = evaluate_provider(
        Profile::Python,
        json!([{
            "component": "provider",
            "rationale": "Grant method compute.",
            "through": [],
            "uses": [{"type": "Order", "members": ["compute"]}]
        }]),
        false,
        |p| selected_provider(p, &["compute"]),
        |reply| {
            push_python_order_fixture(reply, &[("SYM-Order-count", "count")], Some("compute"));
            push_ref_edge(
                reply,
                "REF-method",
                Some("app.provider.Order.compute"),
                Status::Resolved,
            );
        },
    );
    assert_eq!(verdict(&method_grant, "REQ").0, "PASS");

    // Both field and method declared with the same name on attribute access -> UNKNOWN.
    let attr_collision = evaluate_provider(
        Profile::Python,
        json!([{
            "component": "provider",
            "rationale": "Grant ambiguous member reference.",
            "through": [],
            "uses": [{"type": "Order", "members": ["reference"]}]
        }]),
        false,
        |p| selected_provider(p, &["reference"]),
        |reply| {
            push_python_order_fixture(
                reply,
                &[
                    ("SYM-Order-reference", "reference"),
                    ("SYM-Order-count", "count"),
                ],
                None,
            );
            push_ref_edge(
                reply,
                "REF-dual-attr",
                Some("app.provider.Order.reference"),
                Status::Resolved,
            );
        },
    );
    assert_eq!(verdict(&attr_collision, "REQ").0, "UNKNOWN");

    // Collision overridden by explicit `through` operation grant for the method -> PASS.
    let through_override = evaluate_provider(
        Profile::Python,
        json!([{
            "component": "provider",
            "rationale": "Grant method explicitly via through.",
            "through": ["orders.call_ref"],
            "uses": [{"type": "Order", "members": ["reference"]}]
        }]),
        false,
        |p| {
            selected_provider(p, &["reference"]);
            p["provides"] = json!([{
                "id": "orders",
                "operations": [{"name": "call_ref", "binding": "app.provider.Order:reference"}]
            }]);
        },
        |reply| {
            push_python_order_fixture(reply, &[("SYM-Order-count", "count")], Some("reference"));
            push_ref_edge(
                reply,
                "REF-through",
                Some("app.provider.Order.reference"),
                Status::Resolved,
            );
        },
    );
    assert_eq!(verdict(&through_override, "REQ").0, "PASS");
}

#[test]
fn selected_record_written_sites_deny_ungranted_and_nested_fields() {
    let provider = {
        let mut p = node("provider");
        p["types"] = json!([
            {
                "kind": "record",
                "name": "Order",
                "binding": "native.provider:Order",
                "open_fields": true,
                "fields": [
                    {"name": "reference", "type": "text"},
                    {"name": "count", "type": "integer"},
                    {"name": "child", "type": "Child"}
                ]
            },
            {
                "kind": "record",
                "name": "Child",
                "binding": "native.provider:Child",
                "fields": [{"name": "secret", "type": "text"}]
            }
        ]);
        p
    };

    let uses_ref = json!({
        "component": "provider",
        "rationale": "Read only reference.",
        "through": [],
        "uses": [{"type": "Order", "members": ["reference"]}]
    });
    let transport_only = json!({
        "component": "provider",
        "rationale": "Transport only.",
        "through": [],
        "types": ["Order"]
    });
    let uses_child = json!({
        "component": "provider",
        "rationale": "Read Order.child without granting Child.secret.",
        "through": [],
        "uses": [{"type": "Order", "members": ["child"]}]
    });

    for (grant, owner_name, member_name, expected) in [
        (&uses_ref, "Order", "reference", "PASS"),
        (&uses_ref, "Order", "count", "FAIL"),
        (&uses_ref, "Order", "extra", "FAIL"),
        (&transport_only, "Order", "reference", "FAIL"),
        (&transport_only, "Order", "extra", "FAIL"),
        (&uses_child, "Child", "secret", "FAIL"),
    ] {
        let mut root = node("sys");
        root["contract_mode"] = json!("static_structure");
        root["rules"] = json!([rule("REQ", "complete_requires", json!({}))]);
        let mut consumer = node("consumer");
        consumer["requires"] = json!([grant]);
        let mut reply = order_reply("EVD-entry", true);
        let cfg = &mut reply.facts.written_sites.as_mut().unwrap().configurations[0];
        cfg.sites.truncate(1);
        cfg.bindings[0].name = owner_name.to_owned();
        if let Use::Operation {
            name,
            member,
            field,
            field_public,
            ..
        } = &mut cfg.sites[0].used
        {
            *name = owner_name.to_owned();
            *member = Some(member_name.to_owned());
            *field = true;
            *field_public = Some(true);
        }
        let out = evaluate_reply(root, provider.clone(), consumer, reply);
        assert_eq!(
            verdict(&out, "REQ").0,
            expected,
            "{owner_name}.{member_name} {grant}"
        );
    }
}

#[test]
fn selected_record_factory_only_grant_denies_fields_and_holds_missing_evidence() {
    // Factory operation with omitted signature, no `uses`, and no `types`.
    let factory_grant = json!([{
        "component": "provider",
        "rationale": "Call factory only.",
        "through": ["factory"]
    }]);
    let factory_provider = |p: &mut Value| {
        selected_provider(p, &[]);
        p["provides"] = json!([{
            "id": "factory",
            "operations": [{"name": "make_order", "binding": "app.provider:make_order"}]
        }]);
    };

    for (member, expected) in [("extra", "FAIL"), ("reference", "FAIL")] {
        let out = evaluate_provider(
            Profile::Python,
            factory_grant.clone(),
            false,
            factory_provider,
            |reply| {
                push_python_order_fixture(
                    reply,
                    &[
                        ("SYM-Order-reference", "reference"),
                        ("SYM-Order-extra", "extra"),
                    ],
                    None,
                );
                push_ref_edge(
                    reply,
                    "REF-factory-field",
                    Some(&format!("app.provider.Order.{member}")),
                    Status::Resolved,
                );
            },
        );
        assert_eq!(verdict(&out, "REQ").0, expected, "symbol Order.{member}");
    }

    // Explicitly granting `reference` permits `reference` while still denying `extra`.
    let explicit_ref = json!([{
        "component": "provider",
        "rationale": "Call factory and read reference.",
        "through": ["factory"],
        "uses": [{"type": "Order", "members": ["reference"]}]
    }]);
    for (member, expected) in [("reference", "PASS"), ("extra", "FAIL")] {
        let out = evaluate_provider(
            Profile::Python,
            explicit_ref.clone(),
            false,
            factory_provider,
            |reply| {
                push_python_order_fixture(
                    reply,
                    &[
                        ("SYM-Order-reference", "reference"),
                        ("SYM-Order-extra", "extra"),
                    ],
                    None,
                );
                push_ref_edge(
                    reply,
                    "REF-factory-field",
                    Some(&format!("app.provider.Order.{member}")),
                    Status::Resolved,
                );
            },
        );
        let (status, reason) = verdict(&out, "REQ");
        assert_eq!(status, expected, "explicit Order.{member}: {reason:?}");
    }

    // Missing decisive member evidence (Rust without written_sites) with factory-only grant stays UNKNOWN.
    let missing_evidence = evaluate_with(
        &Needs::from_reasons([Need::SignatureConformity]),
        (Profile::Rust, Producer::Trusted, false),
        factory_grant,
        factory_provider,
        |reply| reply.facts.written_sites = None,
    );
    assert_eq!(verdict(&missing_evidence, "REQ").0, "UNKNOWN");
}

#[test]
fn selected_record_factory_only_written_sites_deny_fields() {
    // Written-site control: factory-only grant denies Order.extra and Order.reference.
    let mut provider = node("provider");
    provider["types"] = json!([{
        "kind": "record",
        "name": "Order",
        "binding": "native.provider:Order",
        "open_fields": true,
        "fields": [{"name": "reference", "type": "text"}]
    }]);
    provider["provides"] = json!([{
        "id": "factory",
        "operations": [{"name": "make_order", "binding": "native.provider:make_order"}]
    }]);
    for member_name in ["extra", "reference"] {
        let mut root = node("sys");
        root["contract_mode"] = json!("static_structure");
        root["rules"] = json!([rule("REQ", "complete_requires", json!({}))]);
        let mut consumer = node("consumer");
        consumer["requires"] = json!([{
            "component": "provider",
            "rationale": "Call factory only.",
            "through": ["factory"]
        }]);
        let mut reply = order_reply("EVD-entry", true);
        let cfg = &mut reply.facts.written_sites.as_mut().unwrap().configurations[0];
        cfg.sites.truncate(1);
        cfg.bindings[0].name = "Order".to_owned();
        if let Use::Operation {
            name,
            member,
            field,
            field_public,
            ..
        } = &mut cfg.sites[0].used
        {
            *name = "Order".to_owned();
            *member = Some(member_name.to_owned());
            *field = true;
            *field_public = Some(true);
        }
        let out = evaluate_reply(root, provider.clone(), consumer, reply);
        assert_eq!(
            verdict(&out, "REQ").0,
            "FAIL",
            "written Order.{member_name}"
        );
    }
}

#[test]
fn unbound_selected_record_factory_only_grant_stays_unknown() {
    let factory_grant = json!([{
        "component": "provider",
        "rationale": "Call factory only.",
        "through": ["factory"]
    }]);
    let unbound_provider = |p: &mut Value| {
        p["types"] = json!([{
            "kind": "record",
            "name": "Order",
            "open_fields": true,
            "fields": [{"name": "reference", "type": "text"}]
        }]);
        p["provides"] = json!([{
            "id": "factory",
            "operations": [{"name": "make_order", "binding": "app.provider:make_order"}]
        }]);
    };
    let symbol_out = evaluate_provider(
        Profile::Python,
        factory_grant.clone(),
        false,
        unbound_provider,
        |reply| {
            push_python_order_fixture(
                reply,
                &[
                    ("SYM-Order-reference", "reference"),
                    ("SYM-Order-extra", "extra"),
                ],
                None,
            );
            push_ref_edge(
                reply,
                "REF-unbound-extra",
                Some("app.provider.Order.extra"),
                Status::Resolved,
            );
        },
    );
    assert_eq!(verdict(&symbol_out, "REQ").0, "UNKNOWN");

    let missing_evidence = evaluate_with(
        &Needs::from_reasons([Need::SignatureConformity]),
        (Profile::Rust, Producer::Trusted, false),
        factory_grant,
        unbound_provider,
        |reply| reply.facts.written_sites = None,
    );
    assert_eq!(verdict(&missing_evidence, "REQ").0, "UNKNOWN");
}
