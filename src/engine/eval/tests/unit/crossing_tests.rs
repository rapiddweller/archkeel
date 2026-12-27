// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;
use archkeel_contract::testing::{node, tree};
use archkeel_facts::envelope::Profile;
use archkeel_model::{Graph, Settings};
use serde_json::json;

#[test]
fn a_proven_grant_stops_the_search_even_after_an_unknown() {
    let mut items = [None, Some(false), Some(true), Some(false)].into_iter();
    assert_eq!(any_covered(items.by_ref()), Some(true));
    assert_eq!(items.next(), Some(Some(false)));
    assert_eq!(any_covered([None, Some(false)]), None);
}

fn grant_model(through: &[&str]) -> Model {
    let mut caller_node = node("caller");
    caller_node["requires"] = json!([{
        "component": "provider",
        "rationale": "Use the selected operations.",
        "through": through
    }]);
    let mut provider_node = node("provider");
    provider_node["modules"] = json!(["app.provider"]);
    provider_node["provides"] = json!([{"id":"api","operations":[
        {"name":"first", "binding":"app.provider:a"},
        {"name":"second", "binding":"app.provider:b"}
    ]}]);
    let built = tree(&[
        ("", node("sys")),
        ("app/caller", caller_node),
        ("app/provider", provider_node),
    ])
    .expect("tree");
    let reply = crate::evidence_scope_tests::base_reply(
        Profile::Python,
        "app",
        &[(
            "FILE-provider",
            "app/provider/__init__.py",
            "app.provider",
            "app",
        )],
    );
    let ingested = archkeel_admission::ingest_typed(reply).expect("reply");
    let settings = Settings::new(
        "app".to_owned(),
        Some(Profile::Python.analysis_capabilities()),
        Vec::new(),
    )
    .with_roots(vec!["app".to_owned()]);
    let graph = Graph::derive_for(&ingested, settings, &Default::default(), Default::default())
        .expect("graph");
    Model::of_directories(built.comparison(), graph, None).expect("model")
}

#[test]
fn only_a_proven_port_supplies_an_audit_operation() {
    let model = grant_model(&["api.first", "api.second"]);
    let component = |name| {
        model
            .component_by_id(model.component(name).unwrap())
            .unwrap()
    };
    let caller = component("caller");
    let provider = component("provider");
    let module = "app.provider";
    for (query, expected, operation) in [
        (PortQuery::Import(module, None, false), None, None),
        (
            PortQuery::Import(module, Some("c"), true),
            Some(false),
            None,
        ),
        (
            PortQuery::Hidden(module, "b"),
            Some(true),
            Some("api.second"),
        ),
        (PortQuery::Prefix(module), Some(true), Some("api.first")),
        (PortQuery::Prefix("app"), Some(false), None),
    ] {
        assert_eq!(
            grant_covers(&model, caller, provider, None, query),
            expected
        );
        assert_eq!(
            find_req_match(&model, caller, provider, None, query),
            operation.map(|op| (Some(op.to_owned()), false))
        );
    }
}

#[test]
fn empty_grant_selectors_permit_nothing() {
    let model = grant_model(&[]);
    let caller = model
        .component_by_id(model.component("caller").unwrap())
        .unwrap();
    let provider = model
        .component_by_id(model.component("provider").unwrap())
        .unwrap();
    assert!(!has_grants(caller));
    assert_eq!(
        grant_covers(
            &model,
            caller,
            provider,
            None,
            PortQuery::Prefix("app.provider")
        ),
        Some(false)
    );
    assert_eq!(
        permits_written(
            &model,
            caller,
            provider,
            "app.provider",
            Some("fn_a"),
            false,
            true,
        )
        .verdict(),
        Some(false)
    );
}
