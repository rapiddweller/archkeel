// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use std::collections::{BTreeMap, BTreeSet};

use super::{add, edge_rows, finish, module_rows, Bucket, Key, Location, Resolution};

fn bucket() -> Bucket {
    Bucket {
        count: 1,
        ..Bucket::default()
    }
}

#[test]
fn one_pair_in_each_resolution_state_has_its_own_stable_identity() {
    let mut buckets: BTreeMap<Key, Bucket> = BTreeMap::new();
    for state in [
        Resolution::Resolved,
        Resolution::Unresolved,
        Resolution::External,
    ] {
        buckets.insert(("a".to_owned(), "b".to_owned(), state, None), bucket());
    }
    let first = finish(buckets, "module");
    let ids: BTreeSet<_> = first.iter().map(|edge| edge.id.clone()).collect();
    assert_eq!(ids.len(), 3);
    let mut again: BTreeMap<Key, Bucket> = BTreeMap::new();
    for state in [
        Resolution::External,
        Resolution::Unresolved,
        Resolution::Resolved,
    ] {
        again.insert(("a".to_owned(), "b".to_owned(), state, None), bucket());
    }
    let second: BTreeSet<_> = finish(again, "module").into_iter().map(|e| e.id).collect();
    assert_eq!(ids, second);
}

#[test]
fn a_level_and_a_pair_order_change_the_identity() {
    let key = |s: &str, t: &str| -> BTreeMap<Key, Bucket> {
        BTreeMap::from([(
            (s.to_owned(), t.to_owned(), Resolution::Resolved, None),
            bucket(),
        )])
    };
    let id = |level, s, t| finish(key(s, t), level).remove(0).id;
    assert_ne!(id("module", "a", "b"), id("component", "a", "b"));
    assert_ne!(id("module", "a", "b"), id("module", "b", "a"));
}

#[test]
fn component_edges_project_model_relationships_and_original_links() {
    let reply = crate::run_tests::reply();
    let facts = &reply.reply().facts;
    let model = crate::run_tests::model_of(&crate::run_tests::contract(&[]), &reply, true);
    let relationships = model.observed_component_relationships(&[facts]);
    let relationship = relationships.first().expect("an observed relationship");
    let import = relationship.imports.first().expect("an observed import");
    let links = BTreeMap::from([(import.id().to_owned(), BTreeSet::from(["RULE".to_owned()]))]);
    let modules = module_rows(&model);
    let (_, edges) = edge_rows(
        &model,
        &[(None, facts)],
        &links,
        &modules,
        &relationships,
        true,
        (&mut BTreeSet::new(), &mut Vec::new()),
    );
    let edge = edges
        .iter()
        .find(|edge| edge.source == relationship.source && edge.target == relationship.target)
        .expect("the published relationship");
    assert_eq!(edge.count, relationship.count());
    assert!(edge.rules.contains("RULE"));
    assert!(edge.facts.iter().any(|fact| fact.id == import.id()) || edge.facts_truncated);
    assert!(import.evidence().iter().all(|id| {
        !facts
            .evidence
            .iter()
            .any(|evidence| evidence.id.as_str() == id)
            || edge
                .evidence
                .iter()
                .any(|location| location.evidence_id == *id)
            || edge.evidence_total > edge.evidence.len()
    }));
    assert_eq!(edges.len(), relationships.len());
}

#[test]
fn component_edge_budget_does_not_remove_declared_counts() {
    let reply = crate::run_tests::reply();
    let facts = &reply.reply().facts;
    let model = crate::run_tests::model_of(&crate::run_tests::contract(&[]), &reply, true);
    let mut topology = super::project_topology(
        Ok(&model),
        &[(None, facts)],
        &archkeel_eval::RunScope::Complete,
        &BTreeMap::new(),
        false,
    );
    assert!(!topology.component_edges.is_empty());
    assert!(topology.requires.iter().any(|row| row.imports > 0));
    let counts = serde_json::to_value(&topology.requires).unwrap();
    topology.budgets.component_edges = 0;
    topology.apply_budgets();
    assert!(topology.truncated);
    assert!(topology.component_edges.is_empty());
    assert_eq!(serde_json::to_value(&topology.requires).unwrap(), counts);
}

#[test]
fn origin_facts_keep_all_evidence_and_count_each_site_once() {
    let ids = ["e1", "e2", "e3", "e4", "e5", "e6"];
    let locations = ids
        .iter()
        .map(|id| {
            (
                *id,
                Location {
                    path: "src/a.rs".to_owned(),
                    line: 1,
                    evidence_id: (*id).to_owned(),
                },
            )
        })
        .collect();
    let links = BTreeMap::new();
    let mut buckets = BTreeMap::new();
    let key = ("a", "b", Resolution::Resolved, None);
    add(
        &mut buckets,
        key,
        "SITE-1",
        ids.into_iter(),
        (&locations, &links, None),
        Some(true),
    );
    add(
        &mut buckets,
        key,
        "SITE-1",
        ["e1"].into_iter(),
        (&locations, &links, None),
        Some(true),
    );
    add(
        &mut buckets,
        key,
        "SITE-2",
        ["e1"].into_iter(),
        (&locations, &links, None),
        Some(true),
    );
    let edge = finish(buckets, "module").remove(0);
    assert_eq!(edge.count, 2);
    assert_eq!((edge.evidence.len(), edge.evidence_total), (5, 6));
    assert_eq!(edge.origin_facts_complete, Some(true));
    let origins = edge.origin_facts.unwrap();
    assert_eq!(origins.len(), 2);
    assert_eq!(origins[0].id, "SITE-1");
    // Adding SITE-1 twice must not repeat "e1": 6 distinct IDs, none lost.
    assert_eq!(origins[0].evidence_ids, ids);
    assert_eq!(origins[1].id, "SITE-2");
}

#[test]
fn module_language_is_published_from_its_model_profile() {
    let reply = crate::run_tests::reply();
    let model = crate::run_tests::model_of(&crate::run_tests::contract(&[]), &reply, true);
    let rows = module_rows(&model);
    assert!(!rows.is_empty());
    for row in rows {
        assert_eq!(row.language, Some("typescript"));
        assert_eq!(
            serde_json::to_value(&row).unwrap()["language"],
            "typescript"
        );
        let mut unknown = row;
        unknown.language = None;
        assert!(serde_json::to_value(unknown).unwrap()["language"].is_null());
    }
}

#[test]
fn ambiguous_evidence_keeps_its_count_but_not_a_guessed_location() {
    use archkeel_model::{Graph, Needs, Settings, TrojanHorses};
    let reply = crate::run_tests::reply();
    let facts = &reply.reply().facts;
    let graph = Graph::derive_for(
        &reply,
        Settings::new(
            "shop".to_owned(),
            Some(facts.analysis_capabilities()),
            Vec::new(),
        ),
        &Needs::default(),
        TrojanHorses::default(),
    )
    .unwrap()
    .with_part("one");
    let import = graph
        .imports()
        .iter()
        .find(|row| {
            !row.evidence().is_empty()
                && row
                    .evidence()
                    .iter()
                    .all(|id| graph.part_of_evidence(id) == Some("one"))
        })
        .expect("recorded import with evidence");
    let import_id = import.id().to_owned();
    let evidence_ids = import.evidence().to_vec();
    let locations = facts
        .evidence
        .iter()
        .map(|row| {
            (
                row.id.as_str(),
                Location {
                    path: row.file.clone(),
                    line: row.line.max(0),
                    evidence_id: row.id.as_str().to_owned(),
                },
            )
        })
        .collect();
    let links = BTreeMap::new();
    let key = ("a", "b", Resolution::Resolved, None);
    let mut known = BTreeMap::new();
    add(
        &mut known,
        key,
        &import_id,
        evidence_ids.iter().map(String::as_str),
        (&locations, &links, Some(&graph)),
        Some(true),
    );
    let known = finish(known, "module").remove(0);
    assert!(!known.evidence.is_empty());
    assert_eq!(known.origin_facts_complete, Some(true));
    let conflicting = graph.with_part("two");
    let mut ambiguous = BTreeMap::new();
    add(
        &mut ambiguous,
        key,
        &import_id,
        evidence_ids.iter().map(String::as_str),
        (&locations, &links, Some(&conflicting)),
        Some(true),
    );
    let ambiguous = finish(ambiguous, "module").remove(0);
    assert_eq!(ambiguous.id, known.id);
    assert_eq!(ambiguous.count, known.count);
    assert_eq!(ambiguous.evidence_total, known.evidence_total);
    assert!(ambiguous.evidence.is_empty());
    assert_eq!(ambiguous.origin_facts_complete, Some(false));
}
