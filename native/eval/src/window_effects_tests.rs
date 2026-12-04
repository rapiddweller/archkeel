// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_contract::ParsedContract;
use archkeel_facts::ids::{FactId, ModuleName};
use archkeel_facts::vocab::ResolutionDimension;
use archkeel_facts::{envelope::Reply, GapFact, Record, Section};
use serde_json::{json, Value};

use archkeel_model::{Graph, Model, Producer, Settings};

const PAGE: &str = "shop.src.presentation.page_x2e_ts";
const ORDER: &str = "shop.src.domain.order_x2e_ts";
const EXECUTION: &str = "UNKNOWN-0000000000000000";

fn empty_reply(change: impl FnOnce(&mut Value)) -> Result<Reply, String> {
    let mut reply = crate::tests::reply_or_refusal(change)?.reply().clone();
    reply.facts.imports.clear();
    reply.facts.coverage.gaps.clear();
    reply.facts.coverage.full_scope = false;
    for section in &mut reply.facts.sections {
        if let Section::Imports(records) = section {
            records.clear();
        }
    }
    Ok(reply)
}

fn add_execution(
    reply: &mut Reply,
    id: &str,
    (source, target): (&str, &str),
    witness: &str,
    no_name_route: bool,
) -> Result<(), &'static str> {
    let mut gap = GapFact::collection("possible execution", target);
    let GapFact::CollectionGap(data) = &mut gap else {
        return Err("collection gap");
    };
    data.source_module = Some(ModuleName::new(source));
    data.dispatch = true;
    data.no_name_route = no_name_route;
    data.resolution_dimension = Some(ResolutionDimension::RuntimeEffects);
    let file = reply
        .facts
        .files
        .iter()
        .find(|file| file.module.as_str() == witness)
        .ok_or("execution site file")?;
    data.file = Some(file.rel_path.clone());
    let mut record = Record::unknown(FactId::new(id), "possible execution", None, source, gap);
    record.evidence_ids.push(file.evidence_id.clone());
    reply.facts.coverage.gaps.push(record.clone());
    for section in &mut reply.facts.sections {
        if let Section::Unknowns(records) = section {
            records.push(record.clone());
        }
    }
    Ok(())
}

#[test]
fn a_return_path_through_another_window_keeps_both_windows_open(
) -> Result<(), Box<dyn std::error::Error>> {
    let mut reply = empty_reply(|_| {})?;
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
        add_execution(
            &mut reply,
            &format!("UNKNOWN-{index:016x}"),
            (source, target),
            source,
            true,
        )?;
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

#[test]
fn a_through_port_discharge_needs_the_provider_publication(
) -> Result<(), Box<dyn std::error::Error>> {
    let reply = empty_reply(|reply| {
        crate::gap_scope_tests::dropping(reply);
        reply["facts"]["capabilities"]["resolution_features"] = json!(["rust-item-routes-v2"]);
        reply["facts"]["validation"]["registered"][0]["optional_features"] =
            json!(["rust-item-routes-v2"]);
        reply["facts"]["validation"]["interface"]["feature"] = json!("rust-item-routes-v2");
    })?;
    let settings = crate::gap_scope_tests::dropping_settings().with_door_rules(true);
    for (public, through, no_name_route, open, dropped) in [
        (json!([]), json!([ORDER]), true, true, false),
        (
            json!([format!("{ORDER}:Order")]),
            json!([ORDER]),
            true,
            true,
            false,
        ),
        (json!([ORDER]), json!([ORDER]), true, false, false),
        (json!([ORDER]), json!([ORDER]), false, true, false),
        (json!([ORDER]), json!([]), true, true, true),
    ] {
        let mut reply = reply.clone();
        add_execution(&mut reply, EXECUTION, (PAGE, ORDER), ORDER, no_name_route)?;
        let ingested = archkeel_store::ingest_typed(reply)?;
        let contract = crate::tests::contract(|contract| {
            contract.as_object_mut().unwrap().remove("declarations");
            contract["rules"]
                .as_array_mut()
                .unwrap()
                .retain(|rule| rule["id"] == "REQUIRES");
            contract["components"][1]["requires"][0]["through"] = through;
            contract["components"][3]["public"] = public;
        })
        .ok_or("complete contract")?;
        let graph = Graph::derive(&ingested, settings.clone()).map_err(|why| why.to_string())?;
        assert!(graph.windows().contains_key(EXECUTION));
        let model = Model::of(&contract, graph, None).map_err(|refused| refused.1.to_string())?;
        let [gap] = model.pairs() else {
            return Err("one observed execution pair".into());
        };
        assert!(gap.observed && gap.execution);
        assert_eq!(gap.no_name_route, no_name_route);
        assert_eq!(crate::pair_dropped(&model, gap), dropped);
        let effects = super::analyze(&model);
        assert_eq!(super::keeps_pair(&model, gap, &effects), open);
        let outcomes = crate::evaluate(&model, None);
        let [outcome] = outcomes.as_slice() else {
            return Err("one rule outcome".into());
        };
        assert_eq!(
            outcome.result().windows(),
            if open { &[EXECUTION][..] } else { &[] }
        );
    }
    Ok(())
}
