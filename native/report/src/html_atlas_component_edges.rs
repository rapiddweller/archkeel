// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Published component imports at each visible level.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{json, Value};

use super::super::atlas_tree::Tree;
use super::super::frame::{Edge, Frame, Topology};

pub(super) fn facts(frame: &Frame, edge: &Edge) -> Vec<Value> {
    let mut facts = BTreeMap::<(Option<&str>, &str), BTreeSet<&str>>::new();
    for fact in edge.facts.iter().chain(edge.origin_facts.iter().flatten()) {
        facts
            .entry((fact.part.as_deref(), &fact.id))
            .or_default()
            .extend(fact.evidence_ids.iter().map(String::as_str));
    }
    facts
        .into_iter()
        .map(|((part, id), evidence)| {
            let locations: Vec<_> = evidence
                .iter()
                .filter_map(|id| {
                    let location = frame.locations.get(*id).or_else(|| {
                        edge.evidence
                            .iter()
                            .find(|location| location.evidence_id == *id)
                    })?;
                    Some(json!({"id": id, "path": location.path, "line": location.line}))
                })
                .collect();
            json!({"id": id, "part": part, "evidence_ids": evidence, "locations": locations})
        })
        .collect()
}

pub(super) fn project(
    level: Option<usize>,
    tree: &Tree,
    topology: &Topology,
    frame: &Frame,
) -> Vec<Value> {
    let ids: BTreeMap<&str, usize> = tree
        .nodes
        .iter()
        .enumerate()
        .map(|(index, node)| (node.id.as_str(), index))
        .collect();
    topology
        .component_edges
        .iter()
        .filter(|edge| edge.resolution == "resolved")
        .filter_map(|edge| {
            let source = tree.child_under(level, *ids.get(edge.source.as_str())?)?;
            let target = tree.child_under(level, *ids.get(edge.target.as_str())?)?;
            if source == target {
                return None;
            }
            let facts = facts(frame, edge);
            let origin_facts = edge.origin_facts.as_ref().map(|rows| rows.iter().map(|fact| json!({
                "id": fact.id, "part": fact.part, "evidence_ids": fact.evidence_ids
            })).collect::<Vec<_>>());
            let evidence = edge
                .evidence
                .iter()
                .map(|location| json!({
                    "id": location.evidence_id, "path": location.path, "line": location.line
                }))
                .collect::<Vec<_>>();
            Some(json!({
                "source_id": tree.nodes[source].id,
                "target_id": tree.nodes[target].id,
                "published_id": edge.id,
                "part": edge.part,
                "component_import": true,
                "import_sites": edge.count,
                "facts": facts,
                "origin_facts": origin_facts,
                "locations": evidence,
                "evidence_total": edge.evidence_total,
                "facts_incomplete": edge.facts_truncated || edge.origin_facts_complete == Some(false)
                    || edge.evidence_total > edge.evidence.len(),
            }))
        })
        .collect()
}
