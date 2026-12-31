// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;
use crate::Conformity;
use archkeel_contract::testing::{node, tree};
use archkeel_facts::data::GapEffect;
use archkeel_facts::envelope::Profile;
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName};
use archkeel_facts::sections::Section;
use archkeel_facts::vocab::ResolutionDimension;
use archkeel_facts::{GapFact, Record, SymbolFact};
use archkeel_model::{Cause, Doubt, Graph, Model, Need, Needs, Producer, Settings, TrojanHorses};
use serde_json::{json, Value};

const CONTRACT_PATH: &str = ".archkeel.json";

fn eval_unused_with_gap(
    runtime_hazard: bool,
    effect: GapEffect,
) -> (Conformity, Vec<Reason>, Vec<String>, usize) {
    let mut root = node("sys");
    root["rules"] = json!([crate::rule_kind_tests::rule(
        "PY-UNUSED",
        "unused_public",
        json!({"source": "pyapp"}),
    )]);
    let mut py_a = node("py_a");
    py_a["provides"] =
        json!([{"id": "pub", "operations": [{"name": "widget", "binding": "pyapp.a:Widget"}]}]);
    let py_b = node("py_b");
    let root_bytes = root.to_string().into_bytes();
    let built = tree(&[("", root), ("py/a", py_a), ("py/b", py_b)]).expect("tree");
    let contract = built.comparison().clone();

    let mut py_reply = crate::evidence_scope_tests::base_reply(
        Profile::Python,
        "py",
        &[
            ("FILE-py-a", "py/a/mod.py", "pyapp.a", "pyapp"),
            ("FILE-py-b", "py/b/mod.py", "pyapp.b", "pyapp"),
        ],
    );
    // Add a published Python class in pyapp.a with no observed user.
    let template = crate::tests::reply(|_| {})
        .expect("base reply")
        .reply()
        .facts
        .sections
        .iter()
        .find_map(|section| match section {
            Section::Symbols(records) => records
                .iter()
                .find(|record| matches!(record.payload(), archkeel_facts::SymbolFact::Class(_)))
                .cloned(),
            _ => None,
        })
        .expect("template class record");
    let mut value = serde_json::to_value(&template).expect("serialize template class");
    value["id"] = json!("SYM-widget");
    value["title"] = json!("pyapp.a:Widget");
    value["subjects"] = json!(["pyapp.a.Widget"]);
    value["evidence_ids"] = json!(["EVD-widget"]);
    value["data"]["module"] = json!("pyapp.a");
    value["data"]["name"] = json!("Widget");
    value["data"]["qualified_name"] = json!("pyapp.a.Widget");
    value["data"]["parent"] = Value::Null;
    value["data"]["visibility_detail"]["kind"] = json!("public");
    value["data"]["visibility_detail"]["basis"] = json!("declared");
    let class_record: Record<SymbolFact> =
        serde_json::from_value(value).expect("deserialize class");
    let evd = crate::evidence_scope_tests::evidence_for("EVD-widget", "py/a/mod.py");
    py_reply.facts.evidence.push(evd);
    for section in &mut py_reply.facts.sections {
        if let Section::Symbols(records) = section {
            records.push(class_record.clone());
        }
    }

    // Add either a non-window scoped gap (unresolved import) or a witnessed runtime window.
    let mut gap = GapFact::resolution("unresolved or runtime effect", "pyapp.b");
    assert!(matches!(gap, GapFact::SourceResolutionGap(_)));
    if let GapFact::SourceResolutionGap(data) = &mut gap {
        data.resolution_dimension = Some(ResolutionDimension::Imports);
        data.runtime_hazard = runtime_hazard;
        data.effect = Some(effect);
    }
    let mut record = Record::unknown(FactId::new("GAP-3222"), "effect", None, "pyapp.b", gap);
    record.evidence_ids.push(EvidenceId::new("EVD-widget"));
    py_reply.facts.coverage.full_scope = false;
    py_reply.facts.coverage.gaps.push(record.clone());
    for section in &mut py_reply.facts.sections {
        if let Section::Unknowns(records) = section {
            records.push(record.clone());
        }
    }

    let needs = Needs::from_reasons([Need::UnusedPublic]);
    let ingested = archkeel_admission::ingest_typed(py_reply).expect("python reply");
    let settings = Settings::new(
        "pyapp".to_owned(),
        Some(Profile::Python.analysis_capabilities()),
        vec![],
    )
    .with_roots(vec!["py".to_owned()])
    .with_producer(Producer::Trusted)
    .with_door_rules(true)
    .with_contract_source(CONTRACT_PATH, &root_bytes);
    let graph =
        Graph::derive_for(&ingested, settings, &needs, TrojanHorses::default()).expect("graph");
    assert_eq!(graph.windows().contains_key("GAP-3222"), runtime_hazard);
    let model = Model::of_directories(&contract, graph, None)
        .map_err(|refused| refused.1)
        .expect("model derives");
    let outcome = crate::evaluate(&model, None)
        .into_iter()
        .find(|row| row.rule() == "PY-UNUSED")
        .expect("PY-UNUSED outcome");
    let result = outcome.result();
    (
        result.conformity(),
        result.holds().to_vec(),
        result.windows().to_vec(),
        outcome.violations().len(),
    )
}

#[test]
fn coverage_hold_matches_only_missing_coverage_and_scoped_gaps() {
    assert!(coverage_hold(&[Reason::Incomplete(
        Incomplete::CoverageGaps {
            whole: 1,
            reported: 1,
        }
    )]));
    assert!(coverage_hold(&[Reason::Incomplete(
        Incomplete::UnknownImports(1)
    )]));
    assert!(coverage_hold(&[Reason::Incomplete(
        Incomplete::NoSourceFiles
    )]));
    assert!(!coverage_hold(&[]));
    assert!(!coverage_hold(&[Reason::NoSubjects]));
    assert!(!coverage_hold(&[Reason::NotComplete(Cause::Receipt(
        "missing receipt"
    ))]));
    assert!(!coverage_hold(&[Reason::NotComplete(Cause::DynamicImport)]));
}

#[test]
fn edges_and_modules_gaps_suppress_unused_public_failure() {
    for effect in [
        GapEffect::Edges {
            sources: vec![ModuleName::new("pyapp.b")],
        },
        GapEffect::Modules {
            modules: vec![ModuleName::new("pyapp.b")],
        },
    ] {
        let (verdict, holds, windows, violations) = eval_unused_with_gap(false, effect);
        assert_eq!(verdict, Conformity::Unknown, "{holds:?}");
        assert_eq!(violations, 0);
        assert!(windows.is_empty());
    }
}

#[test]
fn global_read_gap_keeps_unused_public_failure_with_hold() {
    let (verdict, holds, windows, violations) = eval_unused_with_gap(false, GapEffect::GlobalRead);
    assert_eq!(verdict, Conformity::Fail, "{holds:?}");
    assert_eq!(violations, 1);
    assert!(windows.is_empty());
    assert!(holds.iter().any(|reason| matches!(
        reason,
        Reason::NotComplete(Cause::ScopedGaps(scoped))
            if scoped.ids() == ["GAP-3222"]
    )));
}

#[test]
fn scoped_gap_suppresses_unused_public_failure_and_cites_gap_id() {
    let (verdict, holds, windows, violations) = eval_unused_with_gap(false, GapEffect::EveryModule);
    assert_eq!(verdict, Conformity::Unknown, "{holds:?}");
    assert_eq!(violations, 0);
    assert!(windows.is_empty());
    assert!(holds.iter().any(|reason| matches!(
        reason,
        Reason::NotComplete(Cause::ScopedGaps(scoped)) if scoped.ids() == ["GAP-3222"]
    )));
}

#[test]
fn symbols_only_scoped_gap_keeps_unused_public_failure_with_hold() {
    let (verdict, holds, windows, violations) = eval_unused_with_gap(
        false,
        GapEffect::Symbols {
            modules: vec![ModuleName::new("pyapp.b")],
        },
    );
    assert_eq!(verdict, Conformity::Fail, "{holds:?}");
    assert_eq!(violations, 1);
    assert!(windows.is_empty());
    assert!(holds.iter().any(|reason| matches!(
        reason,
        Reason::NotComplete(Cause::ScopedGaps(scoped))
            if scoped.ids() == ["GAP-3222"]
                && scoped.doubts() == [Doubt::Symbols("pyapp.b".to_owned())]
    )));
}

#[test]
fn witnessed_runtime_window_keeps_unused_public_failure() {
    let (verdict, holds, windows, violations) = eval_unused_with_gap(true, GapEffect::EveryModule);
    assert_eq!(verdict, Conformity::Fail, "{holds:?}");
    assert_eq!(violations, 1);
    assert_eq!(windows, ["GAP-3222"]);
}
