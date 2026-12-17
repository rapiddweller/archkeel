// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::super::edge_rows::{EdgeFact, OriginFact, OriginProvenance};
use super::super::{Component, Counts, Edge, Location, Module, Resolution, Topology};
use serde_json::json;

fn edge(component: &str, path: &str, count: usize, lines: usize) -> Edge {
    Edge {
        id: format!("EDGE-{component}"),
        part: None,
        source: component.to_owned(),
        target: component.to_owned(),
        resolution: Resolution::Resolved,
        target_file: None,
        count,
        evidence_total: lines,
        evidence: (1..=i64::try_from(lines.min(5)).unwrap())
            .map(|line| Location {
                path: path.to_owned(),
                line,
                evidence_id: format!("{path}:{line}"),
            })
            .collect(),
        rules: Default::default(),
        facts: Vec::new(),
        facts_truncated: false,
        origin_facts: None,
        origin_facts_complete: None,
    }
}

#[test]
fn identical_edges_keep_their_ids_and_evidence_in_each_part() {
    let make = |path: &str| {
        let mut row = edge("same", path, 1, 1);
        row.origin_facts = Some(vec![OriginFact {
            id: "SITE-same".to_owned(),
            part: None,
            provenance: OriginProvenance::Compiler,
            evidence_ids: vec![format!("EVD-{path}")],
        }]);
        row.origin_facts_complete = Some(true);
        row
    };
    let part = |path: &str| {
        let mut topology = topology("same", make(path));
        topology.edges.push(make(path));
        topology.total.edges = 1;
        topology.budgets.edges = 2;
        topology
    };
    assert!(json!(make("single.rs")).get("part").is_none());
    let result = Topology::join(
        [
            ("one".to_owned(), Some(part("one.rs"))),
            ("two".to_owned(), Some(part("two.rs"))),
        ],
        None,
    )
    .unwrap();
    assert_eq!((result.total.edges, result.total.component_edges), (2, 2));
    for edges in [&result.edges, &result.component_edges] {
        assert_eq!(edges.len(), 2);
        for (row, part, path) in [(0, "one", "one.rs"), (1, "two", "two.rs")] {
            let edge = &edges[row];
            assert_eq!(edge.id, "EDGE-same");
            assert_eq!(edge.part.as_deref(), Some(part));
            assert_eq!(edge.evidence[0].path, path);
            let origin = &edge.origin_facts.as_ref().unwrap()[0];
            assert_eq!(origin.id, "SITE-same");
            assert_eq!(origin.part.as_deref(), Some(part));
            assert_eq!(origin.evidence_ids, [format!("EVD-{path}")]);
        }
    }
    let published = json!(result);
    assert_eq!(published["edges"][0]["part"], "one");
    assert_eq!(published["component_edges"][1]["part"], "two");
}

fn topology(id: &str, edge: Edge) -> Topology {
    let counts = || Counts {
        components: 1,
        modules: 1,
        edges: 0,
        component_edges: 1,
        evidence_per_edge: edge.evidence_total,
        requires: 0,
        layers: 0,
    };
    let mut topology = Topology {
        target_holds: None,
        version: 1,
        complete: true,
        gaps: Vec::new(),
        truncated: false,
        budgets: Counts {
            components: 2,
            modules: 2,
            component_edges: 2,
            evidence_per_edge: 5,
            ..counts()
        },
        total: counts(),
        components: vec![Component {
            id: id.to_owned(),
            contract_digest: "digest".to_owned(),
            name: id.to_owned(),
            parent: None,
            part: None,
            exact_modules: Vec::new(),
            planned: false,
            layer: None,
            public: Vec::new(),
            responsibilities: Vec::new(),
            forbidden_responsibilities: Vec::new(),
            planned_public: Vec::new(),
        }],
        modules: vec![Module {
            fact_id: format!("FILE-{id}"),
            evidence_id: format!("EVD-{id}"),
            part: None,
            name: id.to_owned(),
            path: format!("{id}.py"),
            component: Some(id.to_owned()),
            ownership: "owned",
            language: Some("python"),
        }],
        edges: Vec::new(),
        component_edges: vec![edge],
        requires: Vec::new(),
        layers: Vec::new(),
    };
    topology.apply_budgets();
    topology
}

#[test]
fn system_topology_keeps_real_parts_and_their_bounded_evidence() {
    let result = Topology::join(
        [
            (
                "one".to_owned(),
                Some(topology("a", edge("a", "a.py", 6, 6))),
            ),
            (
                "two".to_owned(),
                Some(topology("b", edge("b", "b.py", 4, 3))),
            ),
        ],
        None,
    )
    .unwrap();
    assert_eq!(result.components[0].part.as_deref(), Some("one"));
    assert_eq!(result.components[1].part.as_deref(), Some("two"));
    assert_eq!(result.total.components, 2);
    let edge = &result.component_edges[0];
    assert_eq!(
        (edge.count, edge.evidence_total, edge.evidence.len()),
        (6, 6, 5)
    );
    assert!(result.truncated && !result.complete);
    assert_eq!(json!(result)["total"]["component_edges"], 2);
}

#[test]
fn joined_budgets_keep_totals_before_truncation() {
    let mut first = topology("a", edge("a", "a.py", 1, 1));
    first.total.components = 2;
    first.total.modules = 2;
    first.budgets.components = 1;
    first.budgets.modules = 1;
    first.budgets.component_edges = 1;
    first.truncated = true;
    first.complete = false;
    let mut second = topology("b", edge("b", "b.py", 1, 1));
    second.budgets.components = 1;
    second.budgets.modules = 1;
    second.budgets.component_edges = 1;
    let joined = Topology::join(
        [
            ("one".to_owned(), Some(first)),
            ("two".to_owned(), Some(second)),
        ],
        None,
    )
    .unwrap();
    assert_eq!((joined.total.components, joined.total.modules), (3, 3));
    assert_eq!((joined.components.len(), joined.modules.len()), (1, 1));
    assert_eq!(joined.total.component_edges, 2);
    assert_eq!(joined.component_edges.len(), 1);
    assert!(joined.truncated && !joined.complete);
}

#[test]
fn joining_keeps_edge_identity_evidence_and_fact_coverage() {
    let mut row = edge("a", "a.py", 8, 6);
    row.facts.push(EdgeFact {
        id: "original-import".to_owned(),
        part: None,
    });
    row.facts_truncated = true;
    row.origin_facts = Some(vec![OriginFact {
        id: "SITE-1".to_owned(),
        part: None,
        provenance: OriginProvenance::Compiler,
        evidence_ids: vec!["EVD-1".to_owned()],
    }]);
    row.origin_facts_complete = Some(true);
    let result = Topology::join(
        [("part-a".to_owned(), Some(topology("a", row)))],
        Some("open coverage"),
    )
    .unwrap();
    let row = &result.component_edges[0];
    assert_eq!(row.id, "EDGE-a");
    assert_eq!(
        (row.count, row.evidence_total, row.evidence.len()),
        (8, 6, 5)
    );
    assert_eq!(row.evidence[0].evidence_id, "a.py:1");
    assert_eq!(row.facts[0].id, "original-import");
    assert_eq!(row.facts[0].part.as_deref(), Some("part-a"));
    let origin = &row.origin_facts.as_ref().unwrap()[0];
    assert_eq!(origin.part.as_deref(), Some("part-a"));
    assert!(origin.evidence_ids.contains(&"EVD-1".to_owned()));
    assert!(row.facts_truncated && result.truncated && !result.complete);
    assert_eq!(result.gaps, ["open coverage"]);
}

#[test]
fn target_holds_keep_totals_when_evidence_and_items_are_bounded() {
    use super::{TargetEvidence, TargetHold, TargetHolds};
    let mut row = topology("one", edge("one", "a.py", 1, 1));
    row.complete = false;
    row.gaps.push("unknown import target".to_owned());
    row.budgets.edges = 1;
    row.budgets.evidence_per_edge = 1;
    let hold = || TargetHold {
        fact_id: "I".to_owned(),
        source: "a".to_owned(),
        part: None,
        evidence: vec![
            TargetEvidence {
                id: "E1".to_owned(),
                part: None,
            },
            TargetEvidence {
                id: "E2".to_owned(),
                part: None,
            },
        ],
        evidence_total: 2,
        evidence_truncated: false,
    };
    row.target_holds = Some(TargetHolds {
        items: vec![hold(), hold()],
        total: 2,
        truncated: false,
    });
    row.apply_budgets();
    let holds = row.target_holds.unwrap();
    assert_eq!(
        (holds.total, holds.items.len(), holds.truncated),
        (2, 1, true)
    );
    assert_eq!(
        (
            holds.items[0].evidence_total,
            holds.items[0].evidence.len(),
            holds.items[0].evidence_truncated
        ),
        (2, 1, true)
    );
}
