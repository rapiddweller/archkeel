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

#[derive(Clone, Copy)]
enum Access {
    Function,
    Order,
    Nested(&'static str),
}

fn eval_facade_written_op(access: Access, configs: Option<bool>) -> Vec<crate::Outcome> {
    let restrict_type = !matches!(access, Access::Function);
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
    if configs.is_some() {
        facade["provides"][0]["operations"]
            .as_array_mut()
            .unwrap()
            .push(json!({"name":"pong","binding":"native.facade:pong"}));
        consumer["requires"][0]["through"] = json!(["api.ping", "api.pong"]);
    }
    if restrict_type {
        consumer["requires"][0]["modules"] = json!(["native.facade"]);
        facade["types"] = json!([{
            "kind": "record", "name": "Order", "binding": "native.facade:Order",
            "fields": [{"name": "total", "type": "Amount"}]
        }, {
            "kind": "record", "name": "Amount", "binding": "native.facade:Money",
            "fields": [{"name": "value", "type": "integer"}]
        }]);
        consumer["requires"][0]["uses"] = json!([{"type":"Order", "members":["total"]}]);
    }
    let item = match access {
        Access::Function => "ping",
        Access::Order => "Order",
        Access::Nested(_) => "Money",
    };
    let root_bytes = root.to_string().into_bytes();
    let built = tree(&[
        ("", root),
        ("crates/provider", provider),
        ("crates/facade", facade),
        ("crates/consumer", consumer),
    ])
    .expect("tree");

    let mut reply = facade_reply(item);
    if let Access::Nested(member) = access {
        let config = &mut reply.facts.written_sites.as_mut().unwrap().configurations[0];
        select_member(&mut config.sites[0], member);
    }
    if let Some(reverse) = configs {
        let all = &mut reply.facts.written_sites.as_mut().unwrap().configurations;
        let mut second = all[0].clone();
        second.name = "cfg2".into();
        if restrict_type {
            select_member(&mut all[0].sites[0], "secret");
            select_member(&mut second.sites[0], "cost");
        } else {
            second.bindings[0].name = "pong".into();
        }
        all.push(second);
        if reverse {
            all.reverse();
        }
    }
    let ingested = archkeel_admission::ingest_typed(reply).expect("rust reply ingests");
    let settings = Settings::new(
        "native".to_owned(),
        Some(Profile::Rust.analysis_capabilities()),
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

fn select_member(site: &mut Site, selected: &str) {
    if let Use::Operation {
        member, callable, ..
    } = &mut site.used
    {
        *member = Some(selected.into());
        *callable = format!("HASH-{selected}");
    }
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
        original_identity: None,
        reexport_definition: None,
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
            member: None,
            field: false,
            field_public: None,
            callable: "HASH-call".to_owned(),
            nominal: true,
            implementation: None,
        },
    }];
    reply
}

#[test]
fn facade_written_operation_emits_covered_access_decision_for_facade_grant() {
    let outcomes = eval_facade_written_op(Access::Function, None);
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
    let outcomes = eval_facade_written_op(Access::Order, None);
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

#[test]
fn configuration_order_preserves_both_grants() {
    let grants = |reverse| {
        let out = eval_facade_written_op(Access::Function, Some(reverse));
        let mut ports: Vec<_> = out
            .iter()
            .find(|r| r.rule() == "REQ")
            .unwrap()
            .access_decisions()
            .iter()
            .map(|d| {
                assert_eq!(d.evidence, ["EVD-op"]);
                assert_eq!(d.verdict, AccessVerdict::Covered);
                assert_eq!(
                    d.contract_declaration.as_deref(),
                    Some("component:consumer#requires.facade")
                );
                d.granted_operation.clone().unwrap()
            })
            .collect();
        ports.sort();
        ports
    };
    let forward = grants(false);
    assert_eq!(forward, grants(true));
    assert_eq!(forward, ["api.ping", "api.pong"]);
}

#[test]
fn a_module_port_cannot_hide_distinct_denied_members() {
    let findings = |reverse| {
        let out = eval_facade_written_op(Access::Order, Some(reverse));
        let req = out.iter().find(|r| r.rule() == "REQ").unwrap();
        assert!(
            req.access_decisions().is_empty(),
            "{:?}",
            req.access_decisions()
        );
        req.violations()
            .iter()
            .map(|v| v.id().to_owned())
            .collect::<Vec<_>>()
    };
    let ids = findings(false);
    assert_eq!(ids.len(), 2);
    assert_ne!(ids[0], ids[1]);
    assert_eq!(ids, findings(true));
}

#[test]
fn transport_of_a_nested_type_does_not_grant_its_members() {
    let outcomes = eval_facade_written_op(Access::Nested("value"), None);
    let req = outcomes.iter().find(|r| r.rule() == "REQ").unwrap();
    assert_eq!(crate::tree_tests::verdict(&outcomes, "REQ").0, "FAIL");
    assert!(
        matches!(req.violations(), [crate::violation::Violation::Unrequired {
        symbol: Some(symbol), cause: crate::requires_cause::RequiresCause::DeniedMember { .. }, ..
    }] if symbol == "uses:Amount.value")
    );
    assert!(req.access_decisions().is_empty());
}
