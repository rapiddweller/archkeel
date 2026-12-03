// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_contract::ParsedContract;
use archkeel_facts::ids::{FactId, ModuleName};
use archkeel_facts::vocab::ResolutionDimension;
use archkeel_facts::{GapFact, Record, Section};
use serde_json::{json, Value};

use archkeel_model::{Graph, Model, Producer, Settings};

const PAGE: &str = "shop.src.presentation.page_x2e_ts";
const ORDER: &str = "shop.src.domain.order_x2e_ts";

#[test]
fn a_return_path_through_another_window_keeps_both_windows_open(
) -> Result<(), Box<dyn std::error::Error>> {
    let mut reply = crate::tests::reply_or_refusal(|_| {})?.reply().clone();
    let facts = &mut reply.facts;
    facts.imports.clear();
    facts.coverage.gaps.clear();
    facts.coverage.full_scope = false;
    for section in &mut facts.sections {
        if let Section::Imports(records) = section {
            records.clear();
        }
    }
    let mut contract: Value = serde_json::from_str(include_str!(
        "../../../fixtures/H-typescript/architecture-contract.json"
    ))?;
    contract["schema_version"] = json!("3.21.0");
    contract["rules"] = json!([{
        "id": "CYCLES", "kind": "no_component_cycles", "level": "module",
        "rationale": "Disallow a return path.", "provenance": ["p"], "decided_by": "architect"
    }]);
    let ParsedContract::Complete(contract) =
        archkeel_contract::parse(&serde_json::to_vec(&contract)?)?
    else {
        return Err("complete contract".into());
    };
    for (index, (source, target)) in [(PAGE, ORDER), (ORDER, PAGE)].into_iter().enumerate() {
        let mut gap = GapFact::collection("possible execution", target);
        let GapFact::CollectionGap(data) = &mut gap else {
            return Err("collection gap".into());
        };
        data.source_module = Some(ModuleName::new(source));
        data.dispatch = true;
        data.no_name_route = true;
        data.resolution_dimension = Some(ResolutionDimension::RuntimeEffects);
        let file = reply
            .facts
            .files
            .iter()
            .find(|file| file.module.as_str() == source)
            .ok_or("source file")?;
        data.file = Some(file.rel_path.clone());
        let mut record = Record::unknown(
            FactId::new(format!("UNKNOWN-{index:016x}")),
            "possible execution",
            None,
            source,
            gap,
        );
        record.evidence_ids.push(file.evidence_id.clone());
        reply.facts.coverage.gaps.push(record.clone());
        for section in &mut reply.facts.sections {
            if let Section::Unknowns(records) = section {
                records.push(record.clone());
            }
        }
        let settings = Settings::new(
            "shop".to_owned(),
            reply.facts.profile.as_str().to_owned(),
            vec![],
        )
        .with_producer(Producer::Trusted)
        .with_door_rules(true);
        let ingested = archkeel_store::ingest_typed(reply.clone())?;
        let graph = Graph::derive(&ingested, settings).map_err(|reason| reason.to_string())?;
        assert!(graph.imports().is_empty());
        let model = Model::of(&contract, graph, None).map_err(|refused| refused.1.to_string())?;
        let effects = super::analyze(&model);
        assert_eq!(effects.len(), ingested.reply().facts.coverage.gaps.len());
        assert!(effects.values().all(|effect| {
            (effect.unproven || effect.rules.values().any(Option::is_none)) == (index > 0)
        }));
    }
    Ok(())
}
