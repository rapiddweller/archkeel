// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! An optional, bounded display of existing model rows. It makes no decision.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_contract::Lifecycle;
use archkeel_eval::RunScope;
use archkeel_facts::envelope::{Facts, Target};
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::Section;
use archkeel_model::{claims, Graph, Model, ModelTree, Reason, Resolved};
use serde::Serialize;

use crate::topology_declared::{self as declared, LayerOrder, Require};

#[path = "topology_join.rs"]
mod system_join;

const MAX_COMPONENTS: usize = 4_096;
const MAX_MODULES: usize = 10_000;
const MAX_EDGES: usize = 20_000;
const MAX_EVIDENCE: usize = 5;
const MAX_REQUIRES: usize = 20_000;
const MAX_LAYER_ORDERS: usize = 4_096;

/// The bounded topology projection and its coverage markers.
#[derive(Serialize, schemars::JsonSchema)]
#[schemars(description = "")]
pub struct Topology {
    version: u8,
    complete: bool,
    gaps: Vec<String>,
    truncated: bool,
    budgets: Counts,
    total: Counts,
    components: Vec<Component>,
    modules: Vec<Module>,
    edges: Vec<Edge>,
    component_edges: Vec<Edge>,
    /// The declared structure (AD-594): each `requires` entry and each `layer_order`.
    requires: Vec<Require>,
    layers: Vec<LayerOrder>,
}

#[derive(Serialize, schemars::JsonSchema)]
struct Counts {
    components: usize,
    modules: usize,
    edges: usize,
    component_edges: usize,
    evidence_per_edge: usize,
    requires: usize,
    layers: usize,
}

#[derive(Serialize, schemars::JsonSchema)]
struct Component {
    id: String,
    contract_digest: String,
    name: String,
    parent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    part: Option<String>,
    packages: Vec<String>,
    exact_modules: Vec<String>,
    planned: bool,
    /// The declared layer and the declared public surface. Empty when the contract states none.
    layer: Option<String>,
    public: Vec<String>,
    /// What the component is responsible for, as the contract states it.
    responsibilities: Vec<String>,
    /// What the component must not do, as the contract states it.
    forbidden_responsibilities: Vec<String>,
    /// The selectors of its planned surface. Empty when the contract states none.
    planned_public: Vec<String>,
    /// The documents that give the reasons of the component, as the contract names them.
    provenance: Vec<String>,
}

#[derive(Serialize, schemars::JsonSchema)]
struct Module {
    fact_id: String,
    evidence_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    part: Option<String>,
    name: String,
    path: String,
    component: Option<String>,
    ownership: &'static str,
    /// The language of the collector reply that names the module.
    language: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, schemars::JsonSchema)]
struct Location {
    path: String,
    line: i64,
    evidence_id: String,
}

#[derive(PartialEq, Eq, PartialOrd, Ord, Serialize, schemars::JsonSchema)]
struct EdgeFact {
    id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    part: Option<String>,
}

#[derive(Serialize, schemars::JsonSchema)]
struct Edge {
    id: String,
    source: String,
    target: String,
    resolution: &'static str,
    count: usize,
    evidence: Vec<Location>,
    evidence_total: usize,
    facts: Vec<EdgeFact>,
    facts_truncated: bool,
    rules: BTreeSet<String>,
}

#[derive(Default)]
struct Bucket {
    count: usize,
    evidence: BTreeSet<Location>,
    facts: BTreeSet<String>,
    rules: BTreeSet<String>,
}

type Key = (String, String, &'static str);

/// Project the observed and declared topology within the publication budgets.
pub fn project_topology(
    models: Result<&ModelTree, Reason>,
    facts: Option<&Facts>,
    scope: &RunScope,
    links: &BTreeMap<String, BTreeSet<String>>,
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
            (edges, component_edges) = edge_rows(models, facts, links, &modules);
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
    let truncated = total.components > MAX_COMPONENTS
        || total.modules > MAX_MODULES
        || total.edges > MAX_EDGES
        || total.component_edges > MAX_EDGES
        || evidence_per_edge > MAX_EVIDENCE
        || total.requires > MAX_REQUIRES
        || total.layers > MAX_LAYER_ORDERS;
    components.truncate(MAX_COMPONENTS);
    modules.truncate(MAX_MODULES);
    edges.truncate(MAX_EDGES);
    component_edges.truncate(MAX_EDGES);
    requires.truncate(MAX_REQUIRES);
    layers.truncate(MAX_LAYER_ORDERS);
    Topology {
        version: 1,
        complete: gaps.is_empty() && !truncated,
        gaps: gaps.into_iter().collect(),
        truncated,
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
    }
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
        .filter(|edge| edge.resolution == "resolved")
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
    for import in models
        .root()
        .graph()
        .imports()
        .iter()
        .filter(|import| !import.declared())
    {
        // The typed target decides. A profile that reads each target by its module gives the
        // rules `Resolved::Local` for a library or a platform module: it is no module of the
        // scan, so the display calls it external (AD-482).
        let outside = matches!(
            targets.get(import.id()),
            Some(Target::External { .. } | Target::Builtin { .. })
        );
        // A local target that is no listed module (a JSON or asset file that the import names, or
        // a file beside the scan root) has no row to draw: the display calls it external, so
        // that every `resolved` edge ends at a module of the list.
        let resolution = match import.resolved() {
            Resolved::Local if !outside && listed.contains(import.target_module()) => "resolved",
            _ => "external",
        };
        add(
            &mut buckets,
            (import.source_module(), import.target_module(), resolution),
            import.id(),
            import.evidence().iter().map(String::as_str),
            (&locations, links),
        );
    }
    let unresolved: BTreeSet<_> = facts
        .imports
        .iter()
        .filter_map(|target| match target {
            Target::Unresolved { .. } => Some(target.import_id().as_str()),
            _ => None,
        })
        .collect();
    for section in &facts.sections {
        if let Section::Imports(records) = section {
            for record in records
                .iter()
                .filter(|r| unresolved.contains(r.id.as_str()))
            {
                let data = record.data.data();
                add(
                    &mut buckets,
                    (
                        data.source_module.as_str(),
                        data.target_module.as_str(),
                        "unresolved",
                    ),
                    record.id.as_str(),
                    record.evidence_ids.iter().map(|id| id.as_str()),
                    (&locations, links),
                );
            }
        }
    }
    let owners: BTreeMap<_, _> = modules
        .iter()
        .map(|m| {
            (
                m.name.as_str(),
                m.component.as_deref().unwrap_or(m.ownership),
            )
        })
        .collect();
    let mut aggregated: BTreeMap<Key, Bucket> = BTreeMap::new();
    for ((source, target, resolution), bucket) in &buckets {
        let source = owners.get(source.as_str()).copied().unwrap_or("unowned");
        let target = owners.get(target.as_str()).copied().unwrap_or(resolution);
        let row = aggregated
            .entry((source.to_owned(), target.to_owned(), *resolution))
            .or_default();
        row.count += bucket.count;
        row.evidence.extend(bucket.evidence.iter().cloned());
        row.facts.extend(bucket.facts.iter().cloned());
        row.rules.extend(bucket.rules.iter().cloned());
    }
    (finish(buckets, "module"), finish(aggregated, "component"))
}

fn add<'a>(
    buckets: &mut BTreeMap<Key, Bucket>,
    (source, target, resolution): (&str, &str, &'static str),
    import: &str,
    evidence: impl Iterator<Item = &'a str>,
    (locations, links): (
        &BTreeMap<&str, Location>,
        &BTreeMap<String, BTreeSet<String>>,
    ),
) {
    let bucket = buckets
        .entry((source.to_owned(), target.to_owned(), resolution))
        .or_default();
    bucket.count += 1;
    bucket.facts.insert(import.to_owned());
    bucket
        .evidence
        .extend(evidence.filter_map(|id| locations.get(id).cloned()));
    if let Some(rules) = links.get(import) {
        bucket.rules.extend(rules.iter().cloned());
    }
}

fn finish(buckets: BTreeMap<Key, Bucket>, level: &str) -> Vec<Edge> {
    buckets
        .into_iter()
        .map(|((source, target, resolution), bucket)| Edge {
            id: stable_id(
                "EDGE",
                &[
                    Part::Text(level),
                    Part::Text(&source),
                    Part::Text(&target),
                    Part::Text(resolution),
                ],
            ),
            source,
            target,
            resolution,
            count: bucket.count,
            evidence_total: bucket.evidence.len(),
            evidence: bucket.evidence.into_iter().take(MAX_EVIDENCE).collect(),
            facts_truncated: bucket.facts.len() > MAX_EVIDENCE,
            facts: bucket
                .facts
                .into_iter()
                .take(MAX_EVIDENCE)
                .map(|id| EdgeFact { id, part: None })
                .collect(),
            rules: bucket.rules,
        })
        .collect()
}

#[cfg(test)]
#[path = "topology_projection_tests.rs"]
mod tests;
