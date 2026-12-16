// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use crate::testing::{node, tree};
use serde_json::{json, Value};

fn provider() -> Value {
    let mut p = node("provider");
    p["types"] = json!([
        {"kind":"opaque","name":"Id","binding":"app.provider:Id"},
        {"kind":"record","name":"Child","binding":"app.provider:Child","projection":["Id"]},
        {"kind":"record","name":"Row","binding":"app.provider:Row","projection":["Child"],
         "methods":[{"name":"read"}]}
    ]);
    p
}

fn build(p: Value, grant: Value) -> Result<crate::policy::ContractTree, crate::policy::TreeError> {
    let mut c = node("consumer");
    c["requires"] = json!([grant]);
    tree(&[("", node("root")), ("provider", p), ("consumer", c)])
}

#[test]
fn projection_requires_an_explicit_grant_and_only_transports_nested_types() {
    let mut p = provider();
    p["provides"] = json!([{"id":"rows","operations":[{"name":"get","binding":"app.provider:get"}],
        "uses":[{"type":"Row","projection":true,"members":["read"]}]}]);
    let mut grant = json!({"component":"provider","rationale":"Read rows.","through":["rows"]});
    for (selector, direct, projected) in [
        ("rows", json!(null), true),
        ("rows.get", json!(null), false),
        ("rows.get", json!({"type":"Row","members":[]}), false),
        ("rows.get", json!({"type":"Row","projection":true}), true),
    ] {
        grant["through"] = json!([selector]);
        if !direct.is_null() {
            grant["uses"] = json!([direct]);
        }
        let built = build(p.clone(), grant.clone()).unwrap();
        let req = built
            .comparison()
            .components()
            .iter()
            .find(|c| c.id().as_text() == "consumer")
            .unwrap()
            .requires()
            .as_ref()
            .unwrap()
            .first()
            .unwrap();
        if selector == "rows.get" && direct.is_null() {
            assert!(req.uses().is_empty() && req.type_bindings().is_empty());
            continue;
        }
        assert_eq!(
            req.type_bindings(),
            &["app.provider:Id", "app.provider:Child", "app.provider:Row"]
        );
        let uses = serde_json::to_value(req.uses()).unwrap();
        assert_eq!(uses.as_array().unwrap().len(), 1);
        assert_eq!(uses[0]["projection"] == true, projected);
        assert_eq!(
            uses[0]["members"],
            if selector == "rows" {
                json!(["read"])
            } else {
                json!([])
            }
        );
    }
    grant["through"] = json!(["rows"]);
    assert!(build(p, grant).is_err());
}

#[test]
fn projections_refuse_invalid_shapes_bindings_and_grants() {
    let grant = json!({"component":"provider","rationale":"Read rows.","through":[],
        "uses":[{"type":"Row","projection":true}]});
    for record in [
        json!({"kind":"opaque"}),
        json!({"kind":"alias"}),
        json!({"kind":"enumeration","values":["Red"]}),
        json!({"kind":"record","fields":[{"name":"id","type":"text"}]}),
        json!({"kind":"record","fields":[{"name":"id","type":"text"}],"projection":[]}),
        json!({"kind":"record","projection":[],"lifecycle":"planned"}),
        json!({"kind":"record","projection":["Missing"]}),
        json!({"kind":"record","projection":["Id","Id"]}),
        json!({"kind":"record","projection":null}),
        json!({"kind":"record"}),
    ] {
        let mut p = provider();
        p["types"][2] = record;
        p["types"][2]["name"] = json!("Row");
        p["types"][2]["binding"] = json!("app.provider:Row");
        assert!(build(p.clone(), grant.clone()).is_err(), "{p}");
    }
    for invalid in [
        json!({"type":"Row"}),
        json!({"type":"Row","projection":false}),
        json!({"type":"Row","projection":null}),
        json!({"type":"Row","projection":true,"members":["field"]}),
    ] {
        let mut g = grant.clone();
        g["uses"] = json!([invalid]);
        assert!(build(provider(), g.clone()).is_err(), "{g}");
    }
    for i in [0, 2] {
        let mut p = provider();
        p["types"][i].as_object_mut().unwrap().remove("binding");
        assert!(build(p, grant.clone()).is_err());
    }
    let mut p = provider();
    p["lifecycle"] = json!("planned");
    assert!(build(p, grant.clone()).is_err());
    let mut p = provider();
    p["types"][0]["binding"] = json!("app.provider:Row");
    assert!(build(p, grant).is_err());
}
