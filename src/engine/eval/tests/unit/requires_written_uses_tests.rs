// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

#[path = "requires_grant_isolation_tests.rs"]
mod grant_isolation;

fn order_entry(entry_evidence: &str, resolved: bool) -> Site {
    Site {
        source: "native.consumer".into(),
        evidence: entry_evidence.into(),
        identity: Some("ENTRY".into()),
        target_kind: None,
        other_crate: false,
        used: Use::Entry {
            module: "native.provider".into(),
            name: Some("Order".into()),
            identity: if resolved { "ID-Order" } else { "ID-other" }.into(),
            member: None,
            prefix: false,
            origin: None,
        },
    }
}

fn written_access(
    entry_evidence: &str,
    resolved: bool,
    selected: Option<&str>,
    extra: bool,
    (grant_type, member): (&str, &str),
) -> Vec<crate::Outcome> {
    let mut root = node("sys");
    root["rules"] = json!([rule("REQ", "complete_requires", json!({}))]);
    let mut provider = node("provider");
    provider["types"] = json!([{
        "kind": "record",
        "name": "Order",
        "binding": "native.provider:Order",
        "fields": [{"name": "total", "type": "integer"}]
    }, {
        "kind": "record",
        "name": "Cart",
        "binding": "native.provider:Cart",
        "fields": [{"name": "order", "type": "Order"}]
    }]);
    let mut consumer = node("consumer");
    consumer["requires"] = json!([{
        "component": "provider",
        "rationale": "Read one field.",
        "through": [],
        "uses": [{"type": grant_type, "members": [member]}]
    }]);
    if extra {
        consumer["requires"][0]["uses"] = json!([
            {"type":"Order", "members":["total"]},
            {"type":"Cart", "members":["order"]}
        ]);
    }
    let mut reply = order_reply(entry_evidence, resolved);
    let cfg = &mut reply.facts.written_sites.as_mut().unwrap().configurations[0];
    cfg.bindings.push(Binding {
        original_identity: None,
        reexport_definition: None,
        identity: "ID-Order".into(),
        module: "native.provider.Order".into(),
        name: "total".into(),
        exposed: true,
    });
    if let Use::Operation { member, .. } = &mut cfg.sites[0].used {
        *member = selected.map(str::to_owned);
    }
    if extra {
        cfg.bindings.push(Binding {
            original_identity: None,
            reexport_definition: None,
            identity: "ID-Cart".into(),
            module: "native.provider".into(),
            name: "Cart".into(),
            exposed: true,
        });
        let mut other = cfg.sites[0].clone();
        other.evidence = "EVD-extra".into();
        if let Use::Operation {
            owner,
            name,
            callable,
            member,
            ..
        } = &mut other.used
        {
            *member = None;
            *owner = Some("ID-Cart".into());
            *name = "Cart".into();
            *callable = "HASH-other".into();
        }
        cfg.sites.push(other);
        reply
            .facts
            .evidence
            .push(evidence_for("EVD-extra", "crates/consumer/src/lib.rs"));
    }
    evaluate_reply(root, provider, consumer, reply)
}

pub(super) fn evaluate_reply(
    root: serde_json::Value,
    provider: serde_json::Value,
    consumer: serde_json::Value,
    reply: Reply,
) -> Vec<crate::Outcome> {
    let root_bytes = root.to_string().into_bytes();
    let built = tree(&[
        ("", root),
        ("crates/provider", provider),
        ("crates/consumer", consumer),
    ])
    .expect("tree");

    let ingested = archkeel_admission::ingest_typed(reply).expect("rust reply ingests");
    let settings = Settings::new(
        "native".to_owned(),
        Some(Profile::Rust.analysis_capabilities()),
        Vec::new(),
    )
    .with_roots(vec!["crates".to_owned()])
    .with_producer(Producer::Trusted)
    .with_contract_source(CONTRACT_PATH, &root_bytes);
    let graph = Graph::derive_for(
        &ingested,
        settings,
        &Needs::default(),
        TrojanHorses::default(),
    )
    .expect("graph");
    let model = Model::of_directories(built.comparison(), graph, None)
        .map_err(|r| r.1)
        .expect("model");
    crate::evaluate(&model, None)
}

pub(super) fn order_reply(entry_evidence: &str, resolved: bool) -> Reply {
    let mut reply = base_reply(
        Profile::Rust,
        "crates",
        &[
            (
                "FILE-p",
                "crates/provider/src/lib.rs",
                "native.provider",
                "native",
            ),
            (
                "FILE-internal",
                "crates/provider/src/source.rs",
                "native.provider.source",
                "native",
            ),
            (
                "FILE-c",
                "crates/consumer/src/lib.rs",
                "native.consumer",
                "native",
            ),
        ],
    );
    reply
        .facts
        .evidence
        .push(evidence_for("EVD-field", "crates/consumer/src/lib.rs"));
    if entry_evidence != "EVD-field" {
        reply
            .facts
            .evidence
            .push(evidence_for(entry_evidence, "crates/consumer/src/lib.rs"));
    }
    let sites = reply.facts.written_sites.as_mut().expect("written_sites");
    sites.configurations[0].bindings = vec![Binding {
        original_identity: None,
        reexport_definition: None,
        module: "native.provider".to_owned(),
        name: "Order".to_owned(),
        identity: "ID-Order".to_owned(),
        exposed: true,
    }];
    sites.configurations[0].sites = vec![Site {
        source: "native.consumer".to_owned(),
        target_kind: None,
        other_crate: false,
        evidence: "EVD-field".to_owned(),
        identity: None,
        used: Use::Operation {
            module: Some("native.provider".to_owned()),
            facade: None,
            name: "Order".to_owned(),
            owner: Some("ID-Order".to_owned()),
            member: None,
            field: false,
            field_public: None,
            callable: "HASH-field".to_owned(),
            nominal: true,
            implementation: None,
        },
    }];

    sites.configurations[0]
        .sites
        .push(order_entry(entry_evidence, resolved));
    reply
}

#[test]
fn selected_entry_members_only_check_member_lists() {
    use archkeel_facts::door::UnresolvedCause;

    let mut root = node("sys");
    root["rules"] = json!([rule("REQ", "complete_requires", json!({}))]);
    let mut provider = node("provider");
    provider["types"] = json!([{
        "kind": "enumeration",
        "name": "Order",
        "binding": "native.provider:Order",
        "values": ["First", "Second"]
    }]);
    provider["provides"] = json!([{
        "id": "choices",
        "operations": [],
        "uses": [{"type": "Order", "members": ["First"]}]
    }]);
    for (through, selected, status) in [
        (true, Ok("First"), "PASS"),
        (true, Ok("Second"), "FAIL"),
        (true, Err(UnresolvedCause::UnresolvedBinding), "UNKNOWN"),
        (false, Ok("Second"), "PASS"),
        (false, Err(UnresolvedCause::UnresolvedBinding), "PASS"),
    ] {
        let mut consumer = node("consumer");
        let grant = if through {
            json!({"component": "provider", "rationale": "Read one choice.", "through": ["choices"]})
        } else {
            json!({"component": "provider", "rationale": "Carry the type.", "through": [], "types": ["Order"]})
        };
        consumer["requires"] = json!([grant]);
        let mut reply = order_reply("EVD-entry", true);
        let mut entry = order_entry("EVD-entry", true);
        if let Use::Entry { member, .. } = &mut entry.used {
            *member = Some(selected.map(str::to_owned));
        }
        reply.facts.written_sites.as_mut().unwrap().configurations[0].sites = vec![entry];
        let outcomes = evaluate_reply(root.clone(), provider.clone(), consumer, reply);
        assert_eq!(verdict(&outcomes, "REQ").0, status);
    }
}

#[test]
fn rust_written_doors_only_hold_the_unproven_member_and_shared_evidence() {
    use crate::AccessVerdict::{Covered, Undecided};
    for (entry, resolved, grant_type, expected) in [
        ("EVD-entry", true, ("Order", "total"), Covered),
        ("EVD-entry", true, ("Cart", "order"), Covered),
        ("EVD-field", true, ("Order", "total"), Undecided),
        ("EVD-entry", false, ("Order", "total"), Undecided),
    ] {
        let out = written_access(entry, resolved, None, false, grant_type);
        assert_eq!(verdict(&out, "REQ").0, "UNKNOWN");
        let decisions = out
            .iter()
            .find(|o| o.rule() == "REQ")
            .unwrap()
            .access_decisions();
        assert_eq!(decisions.len(), 2, "{decisions:?}");
        assert!(decisions
            .iter()
            .any(|d| d.evidence == ["EVD-field"] && d.verdict == Undecided));
        assert!(
            decisions
                .iter()
                .any(|d| d.evidence == [entry] && d.verdict == expected),
            "{decisions:?}"
        );
        assert_eq!(
            decisions.iter().filter(|d| d.verdict == Covered).count(),
            usize::from(expected == Covered)
        );
    }
}

#[test]
fn denied_member_never_covers_the_access_or_invalidates_the_import() {
    for extra in [false, true] {
        let out = written_access(
            "EVD-entry",
            true,
            Some("forbidden"),
            extra,
            ("Order", "total"),
        );
        assert_eq!(verdict(&out, "REQ").0, "FAIL");
        let decisions = out
            .iter()
            .find(|r| r.rule() == "REQ")
            .unwrap()
            .access_decisions();
        assert_eq!(decisions.len(), 1 + usize::from(extra), "{decisions:?}");
        assert!(decisions
            .iter()
            .any(|d| d.evidence == ["EVD-entry"] && d.verdict == crate::AccessVerdict::Covered));
        if extra {
            assert!(decisions.iter().any(
                |d| d.evidence == ["EVD-extra"] && d.verdict == crate::AccessVerdict::Undecided
            ));
        }
    }
}

#[test]
fn compiler_selected_member_is_covered() {
    let out = written_access("EVD-entry", true, Some("total"), false, ("Order", "total"));
    assert_eq!(verdict(&out, "REQ").0, "PASS");
    let rule = out.iter().find(|r| r.rule() == "REQ").unwrap();
    let access = rule
        .access_decisions()
        .iter()
        .find(|d| d.evidence == ["EVD-field"])
        .unwrap();
    assert_eq!(access.verdict, crate::AccessVerdict::Covered);
    assert_eq!(
        access.observed_binding.as_deref(),
        Some("native.provider:uses:Order.total")
    );
}

#[derive(Clone, Copy, Debug)]
enum Proof {
    Field,
    Method,
    MethodOnly,
    GrantedMethod,
    NoGrant,
    WrongDefinition,
    WrongMember,
    Foreign,
    Hidden,
    Alias,
    Conflict,
    Missing,
    OtherConfiguration,
}

fn field_access(proof: Proof, static_structure: bool) -> Result<Vec<crate::Outcome>, &'static str> {
    let mut root = node("sys");
    if static_structure {
        root["contract_mode"] = json!("static_structure");
    }
    root["rules"] = json!([rule("REQ", "complete_requires", json!({}))]);
    let mut provider = node("provider");
    provider["types"] = json!([{
        "kind":"record", "name":"Order", "binding":"native.provider:Order",
        "fields":[{"name":"total","type":"integer"},{"name":"amount","type":"integer"}]
    }]);
    provider["provides"] = json!([{"id":"api","operations":[
        {"name":"total","binding":"native.provider.Order:total"}
    ]}]);
    let mut consumer = node("consumer");
    consumer["requires"] = json!([{
        "component":"provider", "rationale":"Read a field.", "through":[],
        "uses":[{"type":"Order","members":["total"]}]
    }]);
    if matches!(
        proof,
        Proof::MethodOnly | Proof::WrongMember | Proof::GrantedMethod
    ) {
        consumer["requires"][0]["uses"][0]["members"] = json!(["amount"]);
        if matches!(proof, Proof::MethodOnly | Proof::GrantedMethod) {
            consumer["requires"][0]["through"] = json!(["api.total"]);
        }
    }
    let mut reply = order_reply("EVD-entry", true);
    let all = &mut reply.facts.written_sites.as_mut().unwrap().configurations;
    let cfg = &mut all[0];
    cfg.sites.truncate(1);
    let Use::Operation {
        module,
        member,
        field,
        facade,
        ..
    } = &mut cfg.sites[0].used
    else {
        return Err("fixture must supply an operation");
    };
    *module = Some("native.provider.source".into());
    *field = !matches!(proof, Proof::Method | Proof::GrantedMethod);
    *member = Some("total".into());
    let mut definition = cfg.bindings[0].clone();
    definition.module = "native.provider.source".into();
    cfg.bindings.push(definition);
    match proof {
        Proof::GrantedMethod => *facade = Some("native.provider".into()),
        Proof::NoGrant => consumer["requires"] = json!([]),
        Proof::WrongDefinition => cfg.bindings[1].identity = "different".into(),
        Proof::Foreign => *facade = Some("native.consumer".into()),
        Proof::Hidden => cfg.bindings[0].exposed = false,
        Proof::Missing => *member = None,
        Proof::Conflict => {
            let mut other = cfg.bindings[0].clone();
            other.identity = "other-id".into();
            cfg.bindings.push(other);
        }
        Proof::Alias => {
            let mut alias = cfg.bindings[0].clone();
            alias.name = "Other".into();
            cfg.bindings.push(alias);
            provider["types"].as_array_mut().unwrap().push(json!({
                "kind":"record","name":"Other","binding":"native.provider:Other",
                "fields":[{"name":"total","type":"integer"}]
            }));
        }
        Proof::OtherConfiguration => {
            let mut second = cfg.clone();
            second.name = "second".into();
            second.bindings[0].identity = "other-id".into();
            all.push(second);
        }
        _ => {}
    }
    Ok(evaluate_reply(root, provider, consumer, reply))
}

#[test]
fn field_requires_one_public_same_provider_binding_and_exact_member() {
    for (proof, expected) in [
        (Proof::Field, "PASS"),
        (Proof::Method, "UNKNOWN"),
        (Proof::WrongMember, "FAIL"),
        (Proof::MethodOnly, "FAIL"),
        (Proof::GrantedMethod, "PASS"),
        (Proof::NoGrant, "FAIL"),
        (Proof::WrongDefinition, "UNKNOWN"),
        (Proof::Foreign, "UNKNOWN"),
        (Proof::Hidden, "UNKNOWN"),
        (Proof::Alias, "UNKNOWN"),
        (Proof::Conflict, "UNKNOWN"),
        (Proof::Missing, "UNKNOWN"),
    ] {
        let out = field_access(proof, false).unwrap();
        let scoped = field_access(proof, true).unwrap();
        let static_expected = match proof {
            Proof::Alias => "UNKNOWN",
            Proof::Method => "FAIL",
            _ => expected,
        };
        assert_eq!(verdict(&scoped, "REQ").0, static_expected, "{proof:?}");
        assert_eq!(verdict(&out, "REQ").0, expected, "{proof:?}");
        if expected == "PASS" {
            let decisions = out
                .iter()
                .find(|r| r.rule() == "REQ")
                .unwrap()
                .access_decisions();
            assert_eq!(decisions.len(), 1);
            let decision = &decisions[0];
            if matches!(proof, Proof::Field) {
                assert_eq!(
                    decision.observed_binding.as_deref(),
                    Some("native.provider.source:uses:Order.total")
                );
            }
            assert_eq!(
                decision.granted_operation.as_deref(),
                Some(if matches!(proof, Proof::GrantedMethod) {
                    "api.total"
                } else {
                    "native.provider:Order"
                })
            );
            assert_eq!(decision.evidence, ["EVD-field"]);
        }
    }
}
