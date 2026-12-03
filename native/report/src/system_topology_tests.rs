// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::super::{Component, Counts, Edge, Location, Module, Topology};
use serde_json::json;

fn edge(path: &str, count: usize, lines: usize) -> Edge {
    Edge {
        id: "external".to_owned(),
        source: "unowned".to_owned(),
        target: "external".to_owned(),
        resolution: "external",
        count,
        evidence_total: lines,
        evidence: (1..=i64::try_from(lines).unwrap())
            .map(|line| Location {
                path: path.to_owned(),
                line,
                evidence_id: format!("{path}:{line}"),
            })
            .collect(),
        rules: Default::default(),
        facts: Vec::new(),
        facts_truncated: false,
    }
}

fn topology(id: &str, edge: Edge) -> Topology {
    let counts = || Counts {
        components: 1,
        modules: 1,
        edges: 0,
        component_edges: 1,
        evidence_per_edge: 5,
        requires: 0,
        layers: 0,
    };
    Topology {
        version: 1,
        complete: true,
        gaps: Vec::new(),
        truncated: false,
        budgets: counts(),
        total: counts(),
        components: vec![Component {
            id: id.to_owned(),
            contract_digest: "digest".to_owned(),
            name: id.to_owned(),
            parent: None,
            part: None,
            packages: Vec::new(),
            exact_modules: Vec::new(),
            planned: false,
            layer: None,
            public: Vec::new(),
            responsibilities: Vec::new(),
            forbidden_responsibilities: Vec::new(),
            planned_public: Vec::new(),
            provenance: Vec::new(),
        }],
        modules: vec![Module {
            fact_id: format!("FILE-{id}"),
            evidence_id: format!("EVD-{id}"),
            part: None,
            name: id.to_owned(),
            path: format!("{id}.py"),
            component: Some(id.to_owned()),
            ownership: "owned",
            language: "python",
        }],
        edges: Vec::new(),
        component_edges: vec![edge],
        requires: Vec::new(),
        layers: Vec::new(),
    }
}

#[test]
fn system_topology_keeps_real_parts_and_a_bounded_evidence_union() {
    let result = Topology::join(
        [
            ("one".to_owned(), Some(topology("a", edge("a.py", 3, 3)))),
            ("two".to_owned(), Some(topology("b", edge("b.py", 4, 3)))),
        ],
        None,
    )
    .unwrap()
    .unwrap();
    assert_eq!(result.components[0].part.as_deref(), Some("one"));
    assert_eq!(result.components[1].part.as_deref(), Some("two"));
    assert_eq!(result.total.components, 2);
    let [edge] = result.component_edges.as_slice() else {
        panic!("expected one joined edge");
    };
    assert_eq!(
        (edge.count, edge.evidence_total, edge.evidence.len()),
        (7, 6, 5)
    );
    assert!(result.truncated && !result.complete);
    assert_eq!(json!(result)["total"]["component_edges"], 1);
}

#[test]
fn shared_edge_evidence_counts_once_and_duplicate_modules_refuse() {
    let result = Topology::join(
        [
            ("one".to_owned(), Some(topology("a", edge("same.py", 1, 1)))),
            ("two".to_owned(), Some(topology("b", edge("same.py", 1, 1)))),
        ],
        None,
    )
    .unwrap()
    .unwrap();
    assert_eq!(result.component_edges[0].evidence_total, 1);
    assert_eq!(result.component_edges[0].count, 2);
    let mut second = topology("b", edge("same.py", 1, 1));
    second.modules[0].name = "a".to_owned();
    let error = Topology::join(
        [
            ("one".to_owned(), Some(topology("a", edge("same.py", 1, 1)))),
            ("two".to_owned(), Some(second)),
        ],
        None,
    )
    .err()
    .unwrap();
    assert!(error.contains("module a"));
}
