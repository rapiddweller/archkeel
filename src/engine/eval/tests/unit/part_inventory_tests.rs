// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The window inventory of each language part (#2264): an open inventory of one part keeps the callback
//! evidence of another part, and a rule over several parts needs the inventory of each one.

use archkeel_contract::fixed_runtime_load::FixedRuntimeLoadRule;
use archkeel_contract::testing::{node, tree};
use archkeel_facts::data::{GapData, GapEffect, OperationAnchor, RuntimeSite, RuntimeSiteKind};
use archkeel_facts::door::{Site, UnresolvedCause, Use};
use archkeel_facts::envelope::{CollectionState, Profile, Reply, ScopeStates};
use archkeel_facts::ids::ModuleName;
use archkeel_facts::indirect_calls::IndirectCalls;
use archkeel_facts::sections::{GapFact, Section};
use archkeel_facts::Record;
use archkeel_model::{Graph, Model, Producer, Settings};
use serde_json::json;

use crate::evidence_scope_tests::{add_whole_scope_gap, base_reply, evidence_for, CONTRACT_PATH};
use crate::rule_kind_tests::rule;
use crate::tree_tests::verdict;

const CALL: &str = "EVD-call";

fn states(windows: CollectionState) -> Option<ScopeStates> {
    Some(ScopeStates {
        source: CollectionState::Complete,
        windows,
        source_calls: CollectionState::NotRequested,
    })
}

/// A Rust part with one callback that the compiler listed as a runtime window.
fn rust_reply() -> Reply {
    let mut reply = base_reply(
        Profile::Rust,
        "rs",
        &[
            ("FILE-rs-a", "rs/a/lib.rs", "native.rs_a", "native"),
            ("FILE-rs-b", "rs/b/lib.rs", "native.rs_b", "native"),
        ],
    );
    let operation = "callback()";
    let anchor = OperationAnchor::of("", operation).expect("anchor");
    let mut data = GapData::at("a callback runs", "native.rs_a");
    data.runtime_hazard = true;
    data.runtime_site_kind = Some(RuntimeSiteKind::RustDispatch);
    data.runtime_site = RuntimeSite::exact("rs/a/lib.rs", "native.rs_a", anchor, operation);
    data.effect = Some(GapEffect::Edges {
        sources: vec![ModuleName::new("native.rs_a")],
    });
    let gap = GapFact::CollectionGap(data);
    let (_, record) = Record::unknown_gap("a callback runs", Some(CALL), "native.rs_a", gap);
    let facts = &mut reply.facts;
    facts.evidence.push(evidence_for(CALL, "rs/a/lib.rs"));
    facts.coverage.full_scope = false;
    facts.coverage.gaps.push(record.clone());
    for section in &mut facts.sections {
        if let Section::Unknowns(records) = section {
            records.push(record.clone());
        }
    }
    let written = facts.written_sites.as_mut().expect("written sites");
    written.configurations[0].sites.push(Site {
        source: "native.rs_a".to_owned(),
        target_kind: None,
        other_crate: false,
        evidence: CALL.to_owned(),
        identity: None,
        used: Use::Unresolved(UnresolvedCause::WindowedCallback),
    });
    facts.coverage.scope_states = states(CollectionState::Complete);
    reply
}

fn studio_reply() -> Reply {
    let file = ("FILE-ts-a", "ts/a/index.ts", "tsapp.a", "tsapp");
    let mut reply = base_reply(Profile::TypeScript, "ts", &[file]);
    reply.facts.coverage.scope_states = states(CollectionState::Complete);
    reply
}

/// The verdicts of the module cycle rule over the Rust components and over every part.
fn cycles(rust: impl FnOnce(&mut Reply), studio: impl FnOnce(&mut Reply)) -> [String; 2] {
    let (mut rust_part, mut studio_part) = (rust_reply(), studio_reply());
    rust(&mut rust_part);
    studio(&mut studio_part);
    let mut root = node("sys");
    root["rules"] = json!([
        rule(
            "RUST",
            "no_component_cycles",
            json!({"level": "module", "components": ["rs_a", "rs_b"]}),
        ),
        rule("ALL", "no_component_cycles", json!({"level": "module"})),
    ]);
    let source = root.to_string().into_bytes();
    let contract = tree(&[
        ("", root),
        ("rs/a", node("rs_a")),
        ("rs/b", node("rs_b")),
        ("ts/a", node("ts_a")),
    ])
    .expect("contract tree");
    let derive = |reply, namespace: &str, profile: Profile, dir: &str| {
        let ingested = archkeel_admission::ingest_typed(reply).expect("reply ingests");
        let settings = Settings::new(namespace.to_owned(), profile.as_str().to_owned(), vec![])
            .with_roots(vec![dir.to_owned()])
            .with_producer(Producer::Trusted)
            .with_door_rules(true)
            .with_contract_source(CONTRACT_PATH, &source);
        crate::tests::derive_graph(&ingested, settings).expect("graph derives")
    };
    let graph = Graph::join(vec![
        derive(rust_part, "native", Profile::Rust, "rs"),
        derive(studio_part, "tsapp", Profile::TypeScript, "ts"),
    ])
    .expect("profiles join");
    let model = Model::of_directories(contract.comparison(), graph, None)
        .map_err(|refused| refused.1)
        .expect("model derives");
    let rows = crate::evaluate_verification(crate::VerificationRequest {
        model: Ok(&model),
        tree_hold: None,
        test_scope: None,
        uml: None,
        fixed: Some(&FixedRuntimeLoadRule::Standalone),
        window_reviews: None,
    });
    ["RUST", "ALL"].map(|id| verdict(&rows.rules, id).0)
}

fn studio_gap(reply: &mut Reply) {
    add_whole_scope_gap(reply, "EVD-ts-gap", "ts/a/index.ts", "tsapp.a");
}

#[test]
fn complete_parts_prove_the_rules_over_one_and_over_several_parts() {
    assert_eq!(cycles(|_| {}, |_| {}), ["PASS", "PASS"]);
}

#[test]
fn a_studio_gap_keeps_the_rust_callback_evidence() {
    assert_eq!(cycles(|_| {}, studio_gap), ["PASS", "UNKNOWN"]);
}

#[test]
fn an_open_rust_inventory_holds_each_rule_that_reads_rust() {
    let partial = |reply: &mut Reply| {
        reply.facts.coverage.scope_states = states(CollectionState::Partial);
    };
    let unlisted = |reply: &mut Reply| {
        reply.facts.indirect_calls = Some(IndirectCalls::default());
    };
    assert_eq!(cycles(partial, |_| {}), ["UNKNOWN", "UNKNOWN"]);
    // The joined graph drops the compiler inventory, so only the Rust part can state this gap.
    assert_eq!(cycles(unlisted, |_| {}), ["UNKNOWN", "UNKNOWN"]);
}

#[test]
fn a_part_without_a_window_state_is_never_complete() {
    let absent = |reply: &mut Reply| reply.facts.coverage.scope_states = None;
    assert_eq!(cycles(absent, |_| {}), ["UNKNOWN", "UNKNOWN"]);
    assert_eq!(cycles(|_| {}, absent), ["PASS", "UNKNOWN"]);
    for windows in [
        CollectionState::Partial,
        CollectionState::Unsupported,
        CollectionState::NotRequested,
    ] {
        let open = |reply: &mut Reply| reply.facts.coverage.scope_states = states(windows);
        assert_eq!(cycles(|_| {}, open), ["PASS", "UNKNOWN"], "{windows:?}");
    }
}
