// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! An optional, bounded display of existing model rows. It makes no decision.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_contract::Lifecycle;
use archkeel_eval::RunScope;
use archkeel_facts::envelope::{Facts, Target};
use archkeel_model::{claims, ComponentRelationship, Graph, Model, Reason};

use crate::topology_declared as declared;
use edge_rows::{finish, observed_target, Bucket, Edge, Key, Location, Resolution, MAX_EVIDENCE};
pub use system_join::Topology;
use system_join::{Component, Counts, Module, TargetHold, TargetHolds};
use target_holds::{add_unresolved, component_edges, raw_ids, target_hold};

#[path = "topology_edge_rows.rs"]
mod edge_rows;
#[path = "topology_join.rs"]
mod system_join;
#[path = "topology_target_holds.rs"]
mod target_holds;

const MAX_COMPONENTS: usize = 4_096;
const MAX_MODULES: usize = 10_000;
const MAX_EDGES: usize = 20_000;
const MAX_REQUIRES: usize = 20_000;
const MAX_LAYER_ORDERS: usize = 4_096;

/// Project the observed and declared topology within the publication budgets.
pub fn project_topology(
    model: Result<&Model, Reason>,
    facts: &[(Option<&str>, &Facts)],
    scope: &RunScope,
    links: &BTreeMap<String, BTreeSet<String>>,
    explorer: bool,
) -> Topology {
    let mut gaps = BTreeSet::new();
    let mut holds = Vec::new();
    // The scope is the one the frame carries: read it from the ruling, not decide it again.
    match scope {
        RunScope::Complete => {}
        RunScope::Open(reason) => {
            gaps.insert(reason.to_string());
        }
    }
    let mut components = Vec::new();
    let mut modules = Vec::new();
    let mut edges = Vec::new();
    let mut component_edges = Vec::new();
    let mut requires = Vec::new();
    let mut layers = Vec::new();
    match (model, facts.is_empty()) {
        (Ok(model), false) => {
            let collected: Vec<&Facts> = facts.iter().map(|(_, facts)| *facts).collect();
            let relationships = model.observed_component_relationships(&collected);
            components = component_rows(model);
            modules = module_rows(model);
            (edges, component_edges) = edge_rows(
                model,
                facts,
                links,
                &modules,
                &relationships,
                explorer,
                (&mut gaps, &mut holds),
            );
            requires = declared::requires(
                declared::pairs(model),
                &model.observed_component_relationship_counts(&relationships),
            );
            layers = declared::layers(model);
        }
        (Err(reason), _) => {
            gaps.insert(reason.to_string());
        }
        (Ok(_), true) => {
            gaps.insert("missing input: collector reply".to_owned());
        }
    }
    let evidence_per_edge = edges
        .iter()
        .chain(&component_edges)
        .map(|edge| edge.evidence_total)
        .max()
        .unwrap_or(0);
    let total = Counts {
        components: components.len(),
        modules: modules.len(),
        edges: edges.len(),
        component_edges: component_edges.len(),
        evidence_per_edge,
        requires: requires.len(),
        layers: layers.len(),
    };
    let mut topology = Topology {
        version: 1,
        complete: gaps.is_empty(),
        gaps: gaps.into_iter().collect(),
        target_holds: (!holds.is_empty()).then_some(TargetHolds {
            total: holds.len(),
            items: holds,
            truncated: false,
        }),
        truncated: false,
        total,
        budgets: Counts {
            components: MAX_COMPONENTS,
            modules: MAX_MODULES,
            edges: MAX_EDGES,
            component_edges: MAX_EDGES,
            evidence_per_edge: MAX_EVIDENCE,
            requires: MAX_REQUIRES,
            layers: MAX_LAYER_ORDERS,
        },
        components,
        modules,
        edges,
        component_edges,
        requires,
        layers,
    };
    topology.apply_budgets();
    topology
}

fn component_rows(model: &Model) -> Vec<Component> {
    let mut rows = Vec::new();
    for component in Model::component_rows(model) {
        let id = component.id().as_text().to_owned();
        let name = component.label().as_text().to_owned();
        rows.push(Component {
            id,
            contract_digest: model.contract().digest().as_text().to_owned(),
            name,
            parent: None,
            part: None,
            exact_modules: component
                .exact_modules()
                .iter()
                .map(|p| p.as_text().to_owned())
                .collect(),
            planned: component.lifecycle() == &Some(Lifecycle::Planned),
            layer: component.layer().clone(),
            public: component
                .public()
                .iter()
                .flatten()
                .map(|p| p.as_text().to_owned())
                .collect(),
            responsibilities: component.responsibilities().clone(),
            forbidden_responsibilities: component.forbidden_responsibilities().clone(),
            planned_public: component
                .planned()
                .iter()
                .flatten()
                .map(|p| p.as_text().to_owned())
                .collect(),
        });
    }
    rows.sort_by(|a, b| a.id.cmp(&b.id));
    rows
}

fn module_rows(model: &Model) -> Vec<Module> {
    let mut rows: Vec<Module> = Graph::module_rows(model.graph())
        .map(|(id, module)| {
            let component = model
                .owner(id)
                .and_then(|owner| model.component_by_id(owner))
                .map(|component| component.id().as_text().to_owned());
            let ownership = if component.is_some() {
                "owned"
            } else if model.component_rows().any(|c| claims(c, module.name())) {
                "ambiguous"
            } else {
                "unowned"
            };
            Module {
                fact_id: module.fact_id().to_owned(),
                evidence_id: module.evidence().to_owned(),
                part: model
                    .graph()
                    .part_of_module(module.name())
                    .map(str::to_owned),
                name: module.name().to_owned(),
                path: module.file().to_owned(),
                component,
                ownership,
                language: model
                    .graph()
                    .analysis_of(module.name())
                    .map(|analysis| analysis.language),
            }
        })
        .collect();
    rows.sort_by(|a, b| (&a.path, &a.name).cmp(&(&b.path, &b.name)));
    rows
}

fn edge_rows(
    model: &Model,
    facts: &[(Option<&str>, &Facts)],
    links: &BTreeMap<String, BTreeSet<String>>,
    modules: &[Module],
    relationships: &[ComponentRelationship<'_>],
    explorer: bool,
    missing: (&mut BTreeSet<String>, &mut Vec<TargetHold>),
) -> (Vec<Edge>, Vec<Edge>) {
    let parts_requested = facts.len() > 1 || facts.iter().any(|(part, _)| part.is_some());
    let locations: BTreeMap<_, _> = facts
        .iter()
        .flat_map(|(_, facts)| facts.evidence.iter())
        .map(|e| {
            (
                e.id.as_str(),
                Location {
                    path: e.file.clone(),
                    line: e.line.max(0),
                    evidence_id: e.id.as_str().to_owned(),
                },
            )
        })
        .collect();
    let targets: BTreeMap<&str, &Target> = facts
        .iter()
        .flat_map(|(_, facts)| facts.imports.iter())
        .map(|target| (target.import_id().as_str(), target))
        .collect();
    let raw = raw_ids(facts);
    let mut buckets = BTreeMap::new();
    let listed: BTreeSet<&str> = modules.iter().map(|m| m.name.as_str()).collect();
    let graph = model.graph();
    let any_written = facts
        .iter()
        .any(|(_, facts)| facts.analysis_capabilities().written_sites_required);
    for import in model
        .graph()
        .imports()
        .iter()
        .filter(|import| !import.declared())
    {
        let written_sites = graph
            .analysis_of(import.source_module())
            .is_some_and(|analysis| analysis.written_sites_required);
        let target = if !parts_requested {
            targets.get(import.id()).copied()
        } else {
            import
                .origin_part()
                .and_then(|part| graph.target_of_import(part, import.id()))
        };
        if parts_requested && !written_sites && target.is_none() {
            missing
                .0
                .insert(format!("unknown import target: {}", import.id()));
            if !raw.contains(&(import.origin_part(), import.id())) {
                missing.1.push(target_hold(
                    import.id(),
                    import.source_module(),
                    import.origin_part(),
                    import.evidence().iter().map(String::as_str),
                    graph,
                ));
            }
            continue;
        }
        let Some((target, resolution, file)) = observed_target(import, target, written_sites)
        else {
            continue;
        };
        // An import of one part to a module of another part: the part that wrote it does not list the module, the
        // system does. The system decides which modules are local.
        let resolution = match resolution {
            Resolution::External if listed.contains(target) => Resolution::Resolved,
            other => other,
        };
        let target_file = file.filter(|_| !listed.contains(target));
        add(
            &mut buckets,
            (import.source_module(), target, resolution, target_file),
            import.id(),
            import.evidence().iter().map(String::as_str),
            (&locations, links, parts_requested.then_some(graph)),
            (explorer && any_written).then(|| model.has_written_coverage()),
        );
    }
    add_unresolved(
        &mut buckets,
        facts,
        &targets,
        (&locations, links, parts_requested.then_some(graph)),
        missing,
    );
    let components = component_edges(
        relationships,
        (&locations, links, parts_requested.then_some(graph)),
        (explorer && any_written).then(|| model.has_written_coverage()),
    );
    (finish(buckets, "module"), components)
}

type EvidenceContext<'a> = (
    &'a BTreeMap<&'a str, Location>,
    &'a BTreeMap<String, BTreeSet<String>>,
    Option<&'a archkeel_model::Graph>,
);

fn add<'a>(
    buckets: &mut BTreeMap<Key, Bucket>,
    (source, target, resolution, target_file): (&str, &str, Resolution, Option<&str>),
    import: &str,
    evidence: impl Iterator<Item = &'a str>,
    (locations, links, graph): EvidenceContext<'_>,
    origins_complete: Option<bool>,
) {
    let bucket = buckets
        .entry((
            source.to_owned(),
            target.to_owned(),
            resolution,
            target_file.map(str::to_owned),
        ))
        .or_default();
    let evidence: Vec<_> = evidence.collect();
    let part = graph.and_then(|graph| {
        let part = graph.part_of_import(import)?;
        (!evidence.is_empty()
            && evidence
                .iter()
                .all(|id| graph.part_of_evidence(id) == Some(part)))
        .then(|| part.to_owned())
    });
    match bucket.facts.entry(import.to_owned()) {
        std::collections::btree_map::Entry::Vacant(entry) => {
            entry.insert(part.clone());
            bucket.count += 1;
        }
        std::collections::btree_map::Entry::Occupied(mut entry) => {
            if entry.get() != &part {
                entry.insert(None);
            }
        }
    }
    bucket.parts_required |= graph.is_some();
    bucket.origin_unknown |= graph.is_some() && part.is_none();
    if let Some(complete) = origins_complete {
        let complete = complete
            && !evidence.is_empty()
            && evidence.iter().all(|id| locations.contains_key(id))
            && graph.is_none_or(|graph| {
                evidence
                    .iter()
                    .all(|id| graph.part_of_evidence(id).is_some())
            });
        *bucket.origins_complete.get_or_insert(true) &= complete;
        bucket
            .origins
            .get_or_insert_with(BTreeMap::new)
            .entry(import.to_owned())
            .or_default()
            .extend(evidence.iter().map(|id| (*id).to_owned()));
    }
    for id in evidence {
        if let Some(location) = locations.get(id) {
            bucket.evidence_ids.insert(id.to_owned());
            if graph.is_none_or(|graph| graph.part_of_evidence(id).is_some()) {
                bucket.evidence.insert(location.clone());
            }
        }
    }
    if let Some(rules) = links.get(import) {
        bucket.rules.extend(rules.iter().cloned());
    }
}

#[cfg(test)]
#[path = "topology_projection_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "topology_target_tests.rs"]
mod target_tests;

#[cfg(test)]
#[path = "topology_fact_origin_tests.rs"]
mod fact_origin_tests;
