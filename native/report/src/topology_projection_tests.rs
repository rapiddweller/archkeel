// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use std::collections::{BTreeMap, BTreeSet};

use super::{edge_rows, finish, module_rows, Bucket, Key, Resolution};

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
    let relationships = model.observed_component_relationships(facts);
    let relationship = relationships.first().expect("an observed relationship");
    let import = relationship.imports.first().expect("an observed import");
    let links = BTreeMap::from([(import.id().to_owned(), BTreeSet::from(["RULE".to_owned()]))]);
    let modules = module_rows(&model, model.root().graph().language());
    let (_, edges) = edge_rows(&model, facts, &links, &modules);
    let edge = edges
        .iter()
        .find(|edge| edge.source == relationship.source && edge.target == relationship.target)
        .expect("the published relationship");
    assert_eq!(edge.count, relationship.imports.len());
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
