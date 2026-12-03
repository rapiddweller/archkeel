// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! An optional, bounded display of existing model rows. It makes no decision.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_contract::Lifecycle;
use archkeel_eval::RunScope;
use archkeel_facts::envelope::{Facts, Target};
use archkeel_facts::Section;
use archkeel_model::{claims, Graph, Model, ModelTree, Reason};

use crate::topology_declared::{self as declared, Require};
use edge_rows::{finish, observed_target, Bucket, Edge, Key, Location, Resolution, MAX_EVIDENCE};
pub use system_join::Topology;
use system_join::{Component, Counts, Module};

#[path = "topology_edge_rows.rs"]
mod edge_rows;
#[path = "topology_join.rs"]
mod system_join;

const MAX_COMPONENTS: usize = 4_096;
const MAX_MODULES: usize = 10_000;
const MAX_EDGES: usize = 20_000;
const MAX_REQUIRES: usize = 20_000;
const MAX_LAYER_ORDERS: usize = 4_096;

/// Project the observed and declared topology within the publication budgets.
pub fn project_topology(
    models: Result<&ModelTree, Reason>,
    facts: Option<&Facts>,
    scope: &RunScope,
    links: &BTreeMap<String, BTreeSet<String>>,
    explorer: bool,
) -> Topology {
    let mut gaps = BTreeSet::new();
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
    match (models, facts) {
        (Ok(models), Some(facts)) => {
            components = component_rows(models);
            modules = module_rows(models, models.root().graph().language());
            (edges, component_edges) = edge_rows(models, facts, links, &modules, explorer);
            requires = require_rows(models, &components, &component_edges);
            layers = declared::layers(models);
        }
        (Err(reason), _) => {
            gaps.insert(reason.to_string());
        }
        (Ok(_), None) => {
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

/// The declared pairs with the observed imports of each. It reads the whole list of the edges,
/// before the budget cuts it.
fn require_rows(models: &ModelTree, components: &[Component], edges: &[Edge]) -> Vec<Require> {
    let parents = components
        .iter()
        .filter_map(|row| Some((row.id.as_str(), row.parent.as_deref()?)))
        .collect();
    let observed = edges
        .iter()
        .filter(|edge| edge.resolution == Resolution::Resolved)
        .map(|edge| (edge.source.as_str(), edge.target.as_str(), edge.count));
    declared::requires(declared::pairs(models), &parents, observed)
}

fn component_rows(models: &ModelTree) -> Vec<Component> {
    let mut keys = BTreeMap::new();
    let mut rows = Vec::new();
    for model in models.models() {
        let mount = model.contract().mount();
        let parent = mount.as_ref().and_then(|key| keys.get(key)).cloned();
        for component in Model::component_rows(model) {
            let id = component.id().as_text().to_owned();
            let name = component.label().as_text().to_owned();
            let key = mount
                .as_ref()
                .map_or_else(|| name.clone(), |key| format!("{key}:{name}"));
            keys.insert(key, id.clone());
            rows.push(Component {
                id,
                contract_digest: model.contract().digest().as_text().to_owned(),
                name,
                parent: parent.clone(),
                part: None,
                packages: component
                    .packages()
                    .iter()
                    .map(|p| p.as_text().to_owned())
                    .collect(),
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
                provenance: component.provenance().clone(),
            });
        }
    }
    rows.sort_by(|a, b| a.id.cmp(&b.id));
    rows
}

fn module_rows(models: &ModelTree, language: &'static str) -> Vec<Module> {
    let tree: Vec<&Model> = models.models().collect();
    let mut rows: Vec<Module> = Graph::module_rows(models.root().graph())
        .map(|(id, module)| {
            let model = tree
                .iter()
                .rev()
                .find(|model| model.holds(id))
                .copied()
                .unwrap_or(models.root());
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
                part: None,
                name: module.name().to_owned(),
                path: module.file().to_owned(),
                component,
                ownership,
                language,
            }
        })
        .collect();
    rows.sort_by(|a, b| (&a.path, &a.name).cmp(&(&b.path, &b.name)));
    rows
}

fn edge_rows(
    models: &ModelTree,
    facts: &Facts,
    links: &BTreeMap<String, BTreeSet<String>>,
    modules: &[Module],
    explorer: bool,
) -> (Vec<Edge>, Vec<Edge>) {
    let locations: BTreeMap<_, _> = facts
        .evidence
        .iter()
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
        .imports
        .iter()
        .map(|target| (target.import_id().as_str(), target))
        .collect();
    let mut buckets = BTreeMap::new();
    let listed: BTreeSet<&str> = modules.iter().map(|m| m.name.as_str()).collect();
    let written_sites = facts.analysis_capabilities().written_sites_required;
    for import in models
        .root()
        .graph()
        .imports()
        .iter()
        .filter(|import| !import.declared())
    {
        let Some((target, resolution, file)) =
            observed_target(import, targets.get(import.id()).copied(), written_sites)
        else {
            continue;
        };
        let target_file = file.filter(|_| !listed.contains(target));
        add(
            &mut buckets,
            (import.source_module(), target, resolution, target_file),
            import.id(),
            import.evidence().iter().map(String::as_str),
            (&locations, links),
            (explorer && written_sites).then(|| models.root().has_written_coverage()),
        );
    }
    for section in &facts.sections {
        if let Section::Imports(records) = section {
            for record in records.iter().filter(|row| {
                matches!(
                    targets.get(row.id.as_str()),
                    Some(Target::Unresolved { .. })
                )
            }) {
                let data = record.data.data();
                add(
                    &mut buckets,
                    (
                        data.source_module.as_str(),
                        data.target_module.as_str(),
                        Resolution::Unresolved,
                        None,
                    ),
                    record.id.as_str(),
                    record.evidence_ids.iter().map(|id| id.as_str()),
                    (&locations, links),
                    None,
                );
            }
        }
    }
    let mut aggregated: BTreeMap<Key, Bucket> = BTreeMap::new();
    for relationship in models.observed_component_relationships(facts) {
        for import in relationship.imports {
            add(
                &mut aggregated,
                (
                    relationship.source,
                    relationship.target,
                    Resolution::Resolved,
                    None,
                ),
                import.id(),
                import.evidence().iter().map(String::as_str),
                (&locations, links),
                (explorer && written_sites).then(|| models.root().has_written_coverage()),
            );
        }
    }
    (finish(buckets, "module"), finish(aggregated, "component"))
}

fn add<'a>(
    buckets: &mut BTreeMap<Key, Bucket>,
    (source, target, resolution, target_file): (&str, &str, Resolution, Option<&str>),
    import: &str,
    evidence: impl Iterator<Item = &'a str>,
    (locations, links): (
        &BTreeMap<&str, Location>,
        &BTreeMap<String, BTreeSet<String>>,
    ),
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
    if bucket.facts.insert(import.to_owned()) {
        bucket.count += 1;
    }
    let evidence: Vec<_> = evidence.collect();
    if let Some(complete) = origins_complete {
        let complete = complete
            && !evidence.is_empty()
            && evidence.iter().all(|id| locations.contains_key(id));
        *bucket.origins_complete.get_or_insert(true) &= complete;
        bucket
            .origins
            .get_or_insert_with(BTreeMap::new)
            .entry(import.to_owned())
            .or_default()
            .extend(evidence.iter().map(|id| (*id).to_owned()));
    }
    bucket.evidence.extend(
        evidence
            .into_iter()
            .filter_map(|id| locations.get(id).cloned()),
    );
    if let Some(rules) = links.get(import) {
        bucket.rules.extend(rules.iter().cloned());
    }
}

#[cfg(test)]
#[path = "topology_projection_tests.rs"]
mod tests;
