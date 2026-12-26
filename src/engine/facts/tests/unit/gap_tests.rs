// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: the source collectors. The wire of a built gap is the wire that the collectors wrote
// with an untyped record before AD-345: the same keys, in the same order.

use serde_json::json;

use super::*;
use crate::type_reach::RefusalCause;

fn gap(fact: GapFact, evidence: Option<&str>, module: &str) -> serde_json::Value {
    let record = Record::unknown(FactId::new("UNKNOWN-1"), "why", evidence, module, fact);
    serde_json::to_value(&record).unwrap()
}

#[test]
fn a_collection_gap_has_the_reason_and_the_module() {
    let fact = GapFact::collection("why", "ns.mod");
    assert_eq!(
        gap(fact, Some("EVD-1"), "ns.mod"),
        json!({
            "id": "UNKNOWN-1", "evidence_class": "UNKNOWN", "area": "source",
            "kind": "collection_gap", "title": "why", "subjects": ["ns.mod"],
            "evidence_ids": ["EVD-1"], "rule_ids": [], "fact_ids": [], "provenance": [],
            "data": {"reason": "why", "module": "ns.mod"},
        })
    );
}

#[test]
fn a_resolution_gap_names_the_dimension_and_an_empty_module_is_no_subject() {
    let fact = GapFact::resolution("why", "");
    let value = gap(fact, None, "");
    assert_eq!(value["kind"], "source_resolution_gap");
    assert_eq!(value["subjects"], json!([]));
    assert_eq!(value["evidence_ids"], json!([]));
    assert_eq!(
        value["data"],
        json!({"reason": "why", "module": "", "resolution_dimension": "imports"})
    );
}

#[test]
fn the_keys_of_the_data_keep_the_order_of_the_untyped_record() {
    let text = serde_json::to_string(&Record::unknown(
        FactId::new("U"),
        "why",
        None,
        "m",
        GapFact::resolution("why", "m"),
    ))
    .unwrap();
    assert!(
        text.ends_with(r#""data":{"reason":"why","module":"m","resolution_dimension":"imports"}}"#)
    );
}

#[test]
fn missing_compiler_facts_leave_the_symbols_of_the_scanned_modules_open() {
    for cause in [
        RefusalCause::OperatorNotAllowed,
        RefusalCause::FactsUnreadable,
        RefusalCause::CargoCheckFailed,
    ] {
        let refusal = FactsRefusal::new(cause, "missing compiler evidence");
        let modules = vec![ModuleName::new("ns.app")];
        let record = Record::compiler_facts_refusal(&refusal, modules.clone());
        let effect = Some(GapEffect::Symbols { modules });
        assert!(matches!(record.payload(), GapFact::CollectionGap(data)
            if data.reason.as_deref() == Some(cause.as_str()) && data.effect == effect));
    }
}

// AD-564: the effect of a gap. A gap without an effect has no `effect` key, so a reply of a
// collector that states no effect keeps its bytes and the model reads the whole scope.
fn with_effect(effect: crate::data::GapEffect) -> serde_json::Value {
    let mut data = GapData::at("why", "ns.mod");
    data.effect = Some(effect);
    serde_json::to_value(&data).unwrap()
}

#[test]
fn each_effect_has_one_wire_shape_and_reads_back() {
    use crate::data::GapEffect;
    let name = |text: &str| ModuleName::new(text);
    let cases = [
        (
            GapEffect::Edges {
                sources: vec![name("ns.mod")],
            },
            json!({"edges": {"sources": ["ns.mod"]}}),
        ),
        (
            GapEffect::Modules {
                modules: vec![name("ns.mod"), name("ns.other")],
            },
            json!({"modules": {"modules": ["ns.mod", "ns.other"]}}),
        ),
        (GapEffect::EveryModule, json!("every_module")),
    ];
    for (effect, wire) in cases {
        let value = with_effect(effect.clone());
        assert_eq!(value["effect"], wire);
        let back: GapData = serde_json::from_value(value).unwrap();
        assert_eq!(back.effect, Some(effect));
    }
}

#[test]
fn a_gap_without_an_effect_has_no_effect_key_and_reads_back_as_none() {
    let value = serde_json::to_value(GapData::at("why", "ns.mod")).unwrap();
    assert_eq!(value, json!({"reason": "why", "module": "ns.mod"}));
    let back: GapData = serde_json::from_value(value).unwrap();
    assert_eq!(back.effect, None);
}

#[test]
fn the_wire_keeps_the_gap_but_cannot_claim_a_live_global_read() {
    let value = with_effect(crate::data::GapEffect::GlobalRead);
    assert_eq!(value, json!({"reason":"why","module":"ns.mod"}));
    let back: GapData = serde_json::from_value(value).unwrap();
    assert_eq!(back.effect, None);
}

#[test]
fn an_effect_that_the_core_does_not_know_is_refused() {
    // A new effect must not be read as a narrower one: the reply does not parse.
    for effect in [
        json!("no_module"),
        json!("global_read"),
        json!({"edges": {"sources": ["m"], "targets": ["n"]}}),
        json!({"pair": {"source": "m", "target": "n"}}),
    ] {
        let value = json!({"reason": "why", "module": "m", "effect": effect});
        assert!(serde_json::from_value::<GapData>(value).is_err());
    }
}

#[test]
fn a_linked_dispatch_keeps_the_same_wire_gap() {
    let mut data = GapData::at("why", "ns.target");
    data.source_module = Some(ModuleName::new("ns.source"));
    let untyped = serde_json::to_value(&data).unwrap();
    data.dispatch = true;
    let wire = serde_json::to_value(&data).unwrap();
    assert_eq!(wire, untyped);
    let decoded: GapData = serde_json::from_value(wire).unwrap();
    assert!(!decoded.dispatch);
}
