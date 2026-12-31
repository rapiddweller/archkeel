// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use crate::grammar::declarations::DeclaredTypeKind;
use crate::testing::{node, tree};
use serde_json::{json, Value};

fn provider_with(record: Value) -> Value {
    let mut p = node("provider");
    p["types"] = json!([record]);
    p
}

fn build(p: Value, grant: Value) -> Result<crate::policy::ContractTree, crate::policy::TreeError> {
    let mut c = node("consumer");
    c["requires"] = json!([grant]);
    tree(&[("", node("root")), ("provider", p), ("consumer", c)])
}

#[test]
fn selected_record_projects_distinct_kind_and_checks_members() {
    let p = provider_with(json!({
        "kind": "record",
        "name": "Order",
        "binding": "app.provider:Order",
        "fields": [{"name": "reference", "type": "text"}],
        "open_fields": true
    }));
    let closed = provider_with(json!({
        "kind": "record",
        "name": "Order",
        "binding": "app.provider:Order",
        "fields": [{"name": "reference", "type": "text"}]
    }));
    let projected = provider_with(json!({
        "kind": "record",
        "name": "Order",
        "binding": "app.provider:Order",
        "projection": []
    }));
    let grant = json!({
        "component": "provider",
        "rationale": "Read reference.",
        "through": [],
        "uses": [{"type": "Order", "members": ["reference"]}]
    });
    let built = build(p, grant.clone()).expect("selected record is valid");
    let spec = &built.comparison().declared_types()[0];
    assert_eq!(spec.kind, DeclaredTypeKind::SelectedRecord);
    assert!(spec.checks_members());
    assert_eq!(spec.fields.len(), 1);
    assert_eq!(spec.fields[0].name, "reference");

    let closed_built = build(closed, grant).expect("closed record is valid");
    assert_eq!(
        closed_built.comparison().declared_types()[0].kind,
        DeclaredTypeKind::Record
    );

    let proj_grant = json!({
        "component": "provider",
        "rationale": "Read public fields.",
        "through": [],
        "uses": [{"type": "Order", "projection": true}]
    });
    let proj_built = build(projected, proj_grant).expect("projection record is valid");
    assert_eq!(
        proj_built.comparison().declared_types()[0].kind,
        DeclaredTypeKind::Projection
    );
}

#[test]
fn selected_record_rejects_invalid_combinations_and_projection_grants() {
    let member_grant = json!({
        "component": "provider",
        "rationale": "Read reference.",
        "through": [],
        "uses": [{"type": "Order", "members": ["reference"]}]
    });
    for invalid in [
        json!({
            "kind": "record", "name": "Order", "binding": "app.provider:Order",
            "fields": [{"name": "reference", "type": "text"}],
            "open_fields": true,
            "projection": []
        }),
        json!({
            "kind": "record", "name": "Order", "binding": "app.provider:Order",
            "open_fields": true,
            "projection": []
        }),
        json!({
            "kind": "record", "name": "Order", "binding": "app.provider:Order",
            "open_fields": true
        }),
        json!({
            "kind": "record", "name": "Order", "binding": "app.provider:Order",
            "fields": [],
            "open_fields": true
        }),
        json!({
            "kind": "record", "name": "Order", "binding": "app.provider:Order",
            "fields": [{"name": "reference", "type": "text"}],
            "open_fields": false
        }),
        json!({
            "kind": "record", "name": "Order", "binding": "app.provider:Order",
            "fields": [{"name": "reference", "type": "text"}],
            "open_fields": null
        }),
    ] {
        assert!(
            build(provider_with(invalid.clone()), member_grant.clone()).is_err(),
            "expected error for {invalid}"
        );
    }

    let valid_selected = provider_with(json!({
        "kind": "record",
        "name": "Order",
        "binding": "app.provider:Order",
        "fields": [{"name": "reference", "type": "text"}],
        "open_fields": true
    }));
    for bad_grant in [
        json!({
            "component": "provider",
            "rationale": "Cannot use projection grant on selected record.",
            "through": [],
            "uses": [{"type": "Order", "projection": true}]
        }),
        json!({
            "component": "provider",
            "rationale": "Cannot grant undeclared field.",
            "through": [],
            "uses": [{"type": "Order", "members": ["extra"]}]
        }),
    ] {
        assert!(
            build(valid_selected.clone(), bad_grant.clone()).is_err(),
            "expected error for {bad_grant}"
        );
    }
}
