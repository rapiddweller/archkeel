// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::{add, edge_rows, finish, module_rows};
use archkeel_model::{Graph, Model, Needs, Producer, Settings, TrojanHorses};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

const FIRST: &str = "IMP-423cab71ac20ad3c";
const SECOND: &str = "IMP-9615d946ad1d6002";

fn retarget(value: &mut Value, changed: &str, template: &str) {
    let facts = &mut value["facts"];
    let records = facts["sections"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|section| section["name"] == "imports")
        .unwrap()["records"]
        .as_array_mut()
        .unwrap();
    let example = records
        .iter()
        .find(|row| row["id"] == template)
        .unwrap()
        .clone();
    let row = records.iter_mut().find(|row| row["id"] == changed).unwrap();
    row["data"]["target_module"] = example["data"]["target_module"].clone();
    row["data"]["target_package"] = example["data"]["target_package"].clone();
    row["subjects"] =
        serde_json::json!([row["data"]["source_module"], row["data"]["target_module"]]);
    let targets = facts["imports"].as_array_mut().unwrap();
    let mut target = targets
        .iter()
        .find(|row| row["import_id"] == template)
        .unwrap()
        .clone();
    target["import_id"] = Value::String(changed.to_owned());
    *targets
        .iter_mut()
        .find(|row| row["import_id"] == changed)
        .unwrap() = target;
}
fn rename(value: &mut Value) {
    match value {
        Value::String(text) => *text = text.replace("shop.", "other."),
        Value::Array(values) => values.iter_mut().for_each(rename),
        Value::Object(values) => values.values_mut().for_each(rename),
        _ => {}
    }
}
fn rename_second(value: &mut Value) {
    match value {
        Value::String(text) if text == SECOND => *text = "IMP-B-UNIQUE".to_owned(),
        Value::Array(values) => values.iter_mut().for_each(rename_second),
        Value::Object(values) => values.values_mut().for_each(rename_second),
        _ => {}
    }
}

fn settings(namespace: &str, reply: &archkeel_admission::Ingested) -> Settings {
    Settings::new(
        namespace.to_owned(),
        Some(reply.reply().facts.analysis_capabilities()),
        Vec::new(),
    )
    .with_roots(vec!["src".to_owned()])
    .with_producer(Producer::Trusted)
}

fn graph(reply: &archkeel_admission::Ingested, namespace: &str, part: &str) -> Graph {
    Graph::derive_for(
        reply,
        settings(namespace, reply),
        &Needs::default(),
        TrojanHorses::default(),
    )
    .unwrap()
    .with_part(part)
}

fn assert_previous_edges(
    model: &Model,
    facts: &[(Option<&str>, &archkeel_facts::envelope::Facts)],
) {
    let targets: BTreeMap<_, _> = facts
        .iter()
        .flat_map(|(_, facts)| facts.imports.iter())
        .map(|target| (target.import_id().as_str(), target))
        .collect();
    let mut before = BTreeMap::new();
    for import in model.graph().imports().iter().filter(|import| {
        import.source_module().ends_with("domain.index_x2e_ts")
            && (import.id() == FIRST
                || (import.source_module().starts_with("shop.") && import.id() == SECOND))
    }) {
        let (target, resolution, _) =
            super::observed_target(import, targets.get(import.id()).copied(), false).unwrap();
        add(
            &mut before,
            (import.source_module(), target, resolution, None),
            import.id(),
            std::iter::empty(),
            (&BTreeMap::new(), &BTreeMap::new(), None),
            None,
        );
    }
    let before = finish(before, "module");
    assert_eq!(before.len(), 3);
    assert!(before.iter().any(|edge| edge.source.starts_with("shop.")
        && edge.target == "other.src.domain.order_x2e_ts"
        && edge.count == 1));
    assert!(before.iter().any(|edge| edge.source.starts_with("shop.")
        && edge.target == "shop.src.domain.repository_x2e_ts"
        && edge.count == 1));
}

fn assert_same_part_occurrences(
    holds: &[Value],
    one: &archkeel_admission::Ingested,
    two: &archkeel_admission::Ingested,
) {
    let same_id: Vec<_> = holds
        .iter()
        .filter(|hold| hold["fact_id"] == FIRST)
        .collect();
    assert_eq!(same_id.len(), 2);
    assert!(same_id
        .iter()
        .any(|hold| hold["source"].as_str().unwrap().starts_with("shop.")));
    assert!(same_id
        .iter()
        .any(|hold| hold["source"].as_str().unwrap().starts_with("other.")));
    assert!(same_id
        .iter()
        .all(|hold| !hold["evidence"].as_array().unwrap().is_empty()));
    for (prefix, reply) in [("shop.", one), ("other.", two)] {
        let hold = same_id
            .iter()
            .find(|hold| hold["source"].as_str().unwrap().starts_with(prefix))
            .unwrap();
        let expected = reply
            .reply()
            .facts
            .sections
            .iter()
            .find_map(|section| match section {
                archkeel_facts::Section::Imports(rows) => {
                    rows.iter().find(|row| row.fact_id().as_str() == FIRST)
                }
                _ => None,
            })
            .unwrap();
        let actual: Vec<_> = hold["evidence"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["id"].as_str().unwrap())
            .collect();
        let original: Vec<_> = expected.evidence_ids.iter().map(|id| id.as_str()).collect();
        assert_eq!(actual, original);
    }
}

fn assert_missing_origin(
    one: &archkeel_admission::Ingested,
    two: &archkeel_admission::Ingested,
    contract: &archkeel_contract::Contract,
    same_part: bool,
) {
    let unbound = Graph::derive_for(
        one,
        settings("shop", one),
        &Needs::default(),
        TrojanHorses::default(),
    )
    .unwrap();
    let (one_graph, one_part, two_part) = if same_part {
        (unbound.with_part("one"), Some("one"), "one")
    } else {
        (unbound, None, "two")
    };
    let joined = Graph::join(vec![one_graph, graph(two, "other", two_part)]).unwrap();
    let model =
        Model::of_directories(contract, joined, archkeel_eval::static_serving(contract)).unwrap();
    let missing_facts = [
        (one_part, &one.reply().facts),
        (Some(two_part), &two.reply().facts),
    ];
    let refs = missing_facts
        .iter()
        .map(|(_, facts)| *facts)
        .collect::<Vec<_>>();
    let relationships = model.observed_component_relationships(&refs);
    let mut gaps = BTreeSet::new();
    let (missing_edges, _) = edge_rows(
        &model,
        &missing_facts,
        &BTreeMap::new(),
        &module_rows(&model),
        &relationships,
        true,
        (&mut gaps, &mut Vec::new()),
    );
    assert!(gaps.contains(&format!("unknown import target: {FIRST}")));
    assert!(!missing_edges
        .iter()
        .any(|edge| edge.source.starts_with("shop.")
            && edge.facts.iter().any(|fact| fact.id == FIRST)));
    let topology = super::project_topology(
        Ok(&model),
        &missing_facts,
        &archkeel_eval::RunScope::Complete,
        &BTreeMap::new(),
        false,
    );
    let wire = serde_json::to_value(topology).unwrap();
    assert_eq!(wire["complete"], false);
    let holds = wire["target_holds"]["items"].as_array().unwrap();
    if same_part {
        assert_same_part_occurrences(holds, one, two);
    }
    let hold = holds
        .iter()
        .find(|hold| {
            hold["fact_id"] == FIRST && hold["source"].as_str().unwrap().starts_with("shop.")
        })
        .unwrap();
    assert!(!hold["evidence"].as_array().unwrap().is_empty());
    let evidence_id = hold["evidence"][0]["id"].as_str().unwrap();
    let evidence = one
        .reply()
        .facts
        .evidence
        .iter()
        .find(|row| row.id.as_str() == evidence_id)
        .unwrap();
    assert!(!evidence.file.is_empty());
    assert!(evidence.line > 0);
    assert!(hold["evidence"]
        .as_array()
        .unwrap()
        .iter()
        .all(|evidence| evidence["id"].as_str().is_some() && evidence.get("part").is_none()));
}

#[test]
fn same_import_id_in_two_parts_uses_each_part_target() {
    let one = crate::run_tests::reply_with(|value| retarget(value, SECOND, FIRST));
    let two = crate::run_tests::reply_with(|value| {
        rename(value);
        retarget(value, FIRST, SECOND);
        retarget(value, SECOND, "IMP_BINDING-020693d915e111e1");
        rename_second(value);
    });
    let joined = Graph::join(vec![
        graph(&one, "shop", "one"),
        graph(&two, "other", "two"),
    ])
    .unwrap();
    let contract = crate::run_tests::contract(&[]);
    let model =
        Model::of_directories(&contract, joined, archkeel_eval::static_serving(&contract)).unwrap();
    let facts = [
        (Some("one"), &one.reply().facts),
        (Some("two"), &two.reply().facts),
    ];
    let refs = facts.iter().map(|(_, facts)| *facts).collect::<Vec<_>>();
    let relationships = model.observed_component_relationships(&refs);
    let modules = module_rows(&model);
    let mut gaps = BTreeSet::new();
    let (edges, components) = edge_rows(
        &model,
        &facts,
        &BTreeMap::new(),
        &modules,
        &relationships,
        true,
        (&mut gaps, &mut Vec::new()),
    );
    let selected = edges
        .iter()
        .filter(|edge| {
            edge.source.ends_with("domain.index_x2e_ts")
                && edge.facts.iter().any(|fact| {
                    fact.id == FIRST || (edge.source.starts_with("shop.") && fact.id == SECOND)
                })
        })
        .collect::<Vec<_>>();
    let from_one = selected
        .iter()
        .find(|edge| {
            edge.source.starts_with("shop.") && edge.target == "shop.src.domain.repository_x2e_ts"
        })
        .unwrap();
    assert_eq!(from_one.count, 2);
    let from_two = selected
        .iter()
        .find(|edge| {
            edge.source.starts_with("other.") && edge.target == "other.src.domain.order_x2e_ts"
        })
        .unwrap();
    assert_eq!(from_two.count, 1);
    assert_eq!(selected.len(), 2);
    assert!(gaps.is_empty());
    for relationship in &relationships {
        let edge = components
            .iter()
            .find(|edge| edge.source == relationship.source && edge.target == relationship.target)
            .unwrap();
        assert_eq!(edge.count, relationship.count());
    }

    assert_previous_edges(&model, &facts);
    assert_missing_origin(&one, &two, &contract, false);
    assert_missing_origin(&one, &two, &contract, true);
}

#[test]
fn written_site_uses_existing_resolution_without_collector_target() {
    let reply = crate::run_tests::reply();
    let graph = graph(&reply, "shop", "one");
    let import = graph.imports().iter().find(|row| !row.declared()).unwrap();
    assert!(super::observed_target(import, None, true).is_some());
    assert!(super::observed_target(import, None, false).is_none());
}
