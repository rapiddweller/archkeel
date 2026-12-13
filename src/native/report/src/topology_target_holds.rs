// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bounded evidence for imports whose target is unknown.

use super::edge_rows::{add, finish, Bucket, Edge, EvidenceContext, Key, Resolution};
use super::system_join::{TargetEvidence, TargetHold};
use archkeel_facts::envelope::{Facts, Target};
use archkeel_facts::Section;
use archkeel_model::{ComponentRelationship, Graph};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn raw_ids<'a>(
    facts: &'a [(Option<&'a str>, &'a Facts)],
) -> BTreeSet<(Option<&'a str>, &'a str)> {
    facts
        .iter()
        .flat_map(|(part, facts)| {
            facts
                .sections
                .iter()
                .flat_map(move |section| match section {
                    Section::Imports(records) => records
                        .iter()
                        .map(|record| (*part, record.fact_id().as_str()))
                        .collect::<Vec<_>>(),
                    _ => Vec::new(),
                })
        })
        .collect()
}

pub(super) fn component_edges(
    relationships: &[ComponentRelationship<'_>],
    context: EvidenceContext<'_>,
    origins_complete: Option<bool>,
) -> Vec<Edge> {
    let mut buckets = BTreeMap::new();
    for relationship in relationships {
        for import in &relationship.imports {
            add(
                &mut buckets,
                (
                    relationship.source,
                    relationship.target,
                    Resolution::Resolved,
                    None,
                ),
                import.id(),
                import.evidence().iter().map(String::as_str),
                context,
                origins_complete,
            );
        }
    }
    finish(buckets, "component")
}

pub(super) fn target_hold<'a>(
    id: &str,
    source: &str,
    part: Option<&str>,
    evidence: impl Iterator<Item = &'a str>,
    graph: &Graph,
) -> TargetHold {
    let evidence: Vec<_> = evidence
        .map(|id| TargetEvidence {
            id: id.to_owned(),
            part: part
                .filter(|part| graph.part_of_evidence(id) == Some(*part))
                .map(str::to_owned),
        })
        .collect();
    TargetHold {
        fact_id: id.to_owned(),
        source: source.to_owned(),
        part: part.map(str::to_owned),
        evidence_total: evidence.len(),
        evidence,
        evidence_truncated: false,
    }
}

pub(super) fn add_unresolved(
    buckets: &mut BTreeMap<Key, Bucket>,
    facts: &[(Option<&str>, &Facts)],
    targets: &BTreeMap<&str, &Target>,
    context: EvidenceContext<'_>,
    missing: (&mut BTreeSet<String>, &mut Vec<TargetHold>),
) {
    for (part, facts) in facts {
        let records = facts.sections.iter().flat_map(|section| match section {
            Section::Imports(records) => records.as_slice(),
            _ => &[],
        });
        for record in records {
            let target = match context.2 {
                None => targets.get(record.fact_id().as_str()).copied(),
                Some(graph) => {
                    part.and_then(|part| graph.target_of_import(part, record.fact_id().as_str()))
                }
            };
            if let (Some(graph), None) = (context.2, target) {
                missing.0.insert(format!(
                    "unknown import target: {}",
                    record.fact_id().as_str()
                ));
                missing.1.push(target_hold(
                    record.fact_id().as_str(),
                    record.payload().data().source_module.as_str(),
                    *part,
                    record.evidence_ids.iter().map(|id| id.as_str()),
                    graph,
                ));
                continue;
            }
            if !matches!(target, Some(Target::Unresolved { .. })) {
                continue;
            }
            let data = record.payload().data();
            add(
                buckets,
                (
                    data.source_module.as_str(),
                    data.target_module.as_str(),
                    Resolution::Unresolved,
                    None,
                ),
                record.fact_id().as_str(),
                record.evidence_ids.iter().map(|id| id.as_str()),
                context,
                None,
            );
        }
    }
}
