// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::{add, finish, Bucket, Location, Resolution};
use std::collections::{BTreeMap, BTreeSet};

#[test]
fn fact_parts_require_unique_import_and_matching_evidence() {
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
            graph.part_of_import(row.id()) == Some("one")
                && !row.evidence().is_empty()
                && row
                    .evidence()
                    .iter()
                    .all(|id| graph.part_of_evidence(id) == Some("one"))
        })
        .expect("recorded import with proven evidence");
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
    assert_eq!(known.count, 1);
    assert_eq!(known.facts[0].part.as_deref(), Some("one"));
    assert_eq!(
        known.origin_facts.as_ref().unwrap()[0].part.as_deref(),
        Some("one")
    );
    assert_eq!(known.origin_facts_complete, Some(true));
    let mut unknown = BTreeMap::new();
    add(
        &mut unknown,
        key,
        &import_id,
        ["not-present"].into_iter(),
        (&locations, &links, Some(&graph)),
        Some(true),
    );
    let unknown = finish(unknown, "module").remove(0);
    assert_eq!(unknown.id, known.id);
    assert_eq!(unknown.count, known.count);
    assert!(unknown.facts[0].part.is_none());
    assert!(unknown.origin_facts.as_ref().unwrap()[0].part.is_none());
    assert_eq!(unknown.origin_facts_complete, Some(false));
    let conflict = graph.with_part("two");
    let mut ambiguous = BTreeMap::new();
    add(
        &mut ambiguous,
        key,
        &import_id,
        evidence_ids.iter().map(String::as_str),
        (&locations, &links, Some(&conflict)),
        Some(true),
    );
    let ambiguous = finish(ambiguous, "module").remove(0);
    assert_eq!(ambiguous.id, known.id);
    assert_eq!(ambiguous.count, known.count);
    assert!(ambiguous.facts[0].part.is_none());
    assert!(ambiguous.origin_facts.as_ref().unwrap()[0].part.is_none());
    assert_eq!(ambiguous.origin_facts_complete, Some(false));
}

#[test]
fn bounded_fact_list_cannot_prove_complete_system_origin() {
    let facts = (0..6)
        .map(|id| (id.to_string(), Some("one".to_owned())))
        .collect();
    let bucket = Bucket {
        count: 6,
        facts,
        parts_required: true,
        origins_complete: Some(true),
        ..Bucket::default()
    };
    let edge = finish(
        BTreeMap::from([(
            ("a".to_owned(), "b".to_owned(), Resolution::Resolved, None),
            bucket,
        )]),
        "module",
    )
    .remove(0);
    assert_eq!(edge.count, 6);
    assert_eq!(edge.facts.len(), 5);
    assert!(edge.facts_truncated);
    assert_eq!(edge.origin_facts_complete, Some(false));
}

fn rewrite_fixture(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::String(text) => {
            *text = text.replace("shop.", "other.");
            if text.starts_with("IMP") || text.starts_with("EVD") {
                *text = format!("two-{text}");
            }
        }
        serde_json::Value::Array(values) => values.iter_mut().for_each(rewrite_fixture),
        serde_json::Value::Object(values) => values.values_mut().for_each(rewrite_fixture),
        _ => {}
    }
}

#[test]
fn mixed_component_aggregate_keeps_proven_fact_parts() {
    use archkeel_model::{Graph, Needs, Settings, TrojanHorses};
    let one = crate::run_tests::reply();
    let two = crate::run_tests::reply_with(rewrite_fixture);
    let graph = |reply: &archkeel_admission::Ingested, namespace: &str, part: &str| {
        Graph::derive_for(
            reply,
            Settings::new(
                namespace.to_owned(),
                Some(reply.reply().facts.analysis_capabilities()),
                Vec::new(),
            ),
            &Needs::default(),
            TrojanHorses::default(),
        )
        .unwrap()
        .with_part(part)
    };
    let graph = Graph::join(vec![
        graph(&one, "shop", "one"),
        graph(&two, "other", "two"),
    ])
    .unwrap();
    let mut imports = Vec::new();
    for part in ["one", "two"] {
        imports.push(
            graph
                .imports()
                .iter()
                .find(|row| {
                    graph.part_of_import(row.id()) == Some(part)
                        && !row.evidence().is_empty()
                        && row
                            .evidence()
                            .iter()
                            .all(|id| graph.part_of_evidence(id) == Some(part))
                })
                .unwrap(),
        );
    }
    let locations = [&one, &two]
        .into_iter()
        .flat_map(|reply| reply.reply().facts.evidence.iter())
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
    let key = ("component-a", "component-b", Resolution::Resolved, None);
    let mut buckets = BTreeMap::new();
    let mut legacy = BTreeMap::new();
    for import in imports {
        add(
            &mut legacy,
            key,
            import.id(),
            import.evidence().iter().map(String::as_str),
            (&locations, &links, None),
            Some(true),
        );
        add(
            &mut buckets,
            key,
            import.id(),
            import.evidence().iter().map(String::as_str),
            (&locations, &links, Some(&graph)),
            Some(true),
        );
    }
    let edge = finish(buckets, "component").remove(0);
    let legacy = finish(legacy, "component").remove(0);
    assert_eq!(edge.id, legacy.id);
    assert_eq!(edge.count, legacy.count);
    assert_eq!(edge.evidence_total, legacy.evidence_total);
    assert_eq!(edge.count, 2);
    assert!(edge.part.is_none());
    assert_eq!(
        edge.facts
            .iter()
            .filter_map(|fact| fact.part.as_deref())
            .collect::<BTreeSet<_>>(),
        BTreeSet::from(["one", "two"])
    );
    assert_eq!(
        edge.origin_facts
            .as_ref()
            .unwrap()
            .iter()
            .filter_map(|fact| fact.part.as_deref())
            .collect::<BTreeSet<_>>(),
        BTreeSet::from(["one", "two"])
    );
    assert_eq!(edge.origin_facts_complete, Some(true));
}
