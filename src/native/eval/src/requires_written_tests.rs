// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_contract::testing::{node, tree};
use archkeel_facts::door::{Binding, Site, Use};
use archkeel_facts::envelope::Profile;
use archkeel_model::{Graph, Model, Needs, Producer, Settings};
use serde_json::json;

use crate::decide::AccessVerdict;
use crate::evidence_scope_tests::{base_reply, evidence_for, CONTRACT_PATH};
use crate::rule_kind_tests::rule;

fn eval_facade_written_op(restrict_type: bool) -> Vec<crate::Outcome> {
    let mut root = node("sys");
    root["rules"] = json!([rule("REQ", "complete_requires", json!({}))]);
    let mut facade = node("facade");
    facade["provides"] = json!([{
        "id": "api",
        "operations": [{"name": "ping", "binding": "native.facade:ping"}]
    }]);
    let mut provider = node("provider");
    provider["provides"] = json!([{
        "id": "other",
        "operations": [{"name": "unrelated", "binding": "native.provider:unrelated"}]
    }]);
    let mut consumer = node("consumer");
    consumer["requires"] = json!([{
        "component": "facade",
        "rationale": "Call facade ping.",
        "through": ["api.ping"]
    }, {
        "component": "provider",
        "rationale": "A different operation cannot explain the facade call.",
        "through": ["other.unrelated"]
    }]);
    if restrict_type {
        facade["types"] = json!([{
            "kind": "record", "name": "Order", "binding": "native.facade:Order",
            "fields": [{"name": "total", "type": "integer"}]
        }]);
        consumer["requires"][0]["uses"] = json!([{"type":"Order", "members":["total"]}]);
    }
    let item = if restrict_type { "Order" } else { "ping" };
    let root_bytes = root.to_string().into_bytes();
    let built = tree(&[
        ("", root),
        ("crates/provider", provider),
        ("crates/facade", facade),
        ("crates/consumer", consumer),
    ])
    .expect("tree");

    let reply = facade_reply(item);
    let ingested = archkeel_store::ingest_typed(reply).expect("rust reply ingests");
    let settings = Settings::new(
        "native".to_owned(),
        Profile::Rust.as_str().to_owned(),
        Vec::new(),
    )
    .with_roots(vec!["crates".to_owned()])
    .with_producer(Producer::Trusted)
    .with_contract_source(CONTRACT_PATH, &root_bytes);
    let graph = Graph::derive_for(&ingested, settings, &Needs::default(), Default::default())
        .expect("graph");
    let model = Model::of_directories(built.comparison(), graph, None)
        .map_err(|r| r.1)
        .expect("model");
    crate::evaluate(&model, None)
}

fn facade_reply(item: &str) -> archkeel_facts::envelope::Reply {
    let mut reply = base_reply(
        Profile::Rust,
        "crates",
        &[
            (
                "FILE-p",
                "crates/provider/lib.rs",
                "native.provider",
                "native",
            ),
            ("FILE-f", "crates/facade/lib.rs", "native.facade", "native"),
            (
                "FILE-c",
                "crates/consumer/lib.rs",
                "native.consumer",
                "native",
            ),
        ],
    );
    reply
        .facts
        .evidence
        .push(evidence_for("EVD-op", "crates/consumer/lib.rs"));
    let cfg = &mut reply
        .facts
        .written_sites
        .as_mut()
        .expect("written")
        .configurations[0];
    cfg.bindings = vec![Binding {
        module: "native.facade".to_owned(),
        name: item.to_owned(),
        identity: format!("ID-{item}"),
        exposed: true,
    }];
    cfg.sites = vec![Site {
        source: "native.consumer".to_owned(),
        target_kind: None,
        other_crate: false,
        evidence: "EVD-op".to_owned(),
        identity: None,
        used: Use::Operation {
            module: Some("native.provider".to_owned()),
            facade: Some("native.facade".to_owned()),
            name: item.to_owned(),
            owner: Some(format!("ID-{item}")),
            callable: "HASH-call".to_owned(),
            nominal: true,
            implementation: None,
        },
    }];
    reply
}

#[test]
fn facade_written_operation_emits_covered_access_decision_for_facade_grant() {
    let outcomes = eval_facade_written_op(false);
    let decisions = outcomes
        .iter()
        .find(|o| o.rule() == "REQ")
        .map_or(&[][..], |o| o.access_decisions());
    let covered: Vec<_> = decisions
        .iter()
        .filter(|d| d.verdict == AccessVerdict::Covered)
        .collect();
    assert_eq!(covered.len(), 1, "decisions: {decisions:?}");
    assert_eq!(
        covered[0].contract_declaration.as_deref(),
        Some("component:consumer#requires.facade")
    );
    assert_eq!(covered[0].granted_operation.as_deref(), Some("api.ping"));
}

#[test]
fn facade_type_grant_cannot_cover_an_unidentified_member() {
    let outcomes = eval_facade_written_op(true);
    let req = outcomes.iter().find(|o| o.rule() == "REQ").unwrap();
    assert_eq!(req.access_decisions().len(), 1);
    let decision = &req.access_decisions()[0];
    assert_eq!(decision.verdict, AccessVerdict::Undecided);
    assert_eq!(
        decision.reason.as_deref(),
        Some("written site does not identify accessed member for grant.uses")
    );
    assert_eq!(crate::tree_tests::verdict(&outcomes, "REQ").0, "UNKNOWN");
}
