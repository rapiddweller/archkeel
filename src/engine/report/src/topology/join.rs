// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Join typed topology projections before a system is published.

use serde::Serialize;

use super::edge_rows::Edge;
use crate::topology::declared::{DeclaredLayerOrder, Require};

/// The bounded topology projection and its coverage markers.
#[derive(Serialize, ::schemars::JsonSchema)]
#[schemars(description = "")]
pub struct Topology {
    pub(super) version: u8,
    pub(super) complete: bool,
    pub(super) gaps: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) target_holds: Option<TargetHolds>,
    pub(super) truncated: bool,
    pub(super) budgets: Counts,
    pub(super) total: Counts,
    pub(super) components: Vec<Component>,
    pub(super) modules: Vec<Module>,
    pub(super) edges: Vec<Edge>,
    pub(super) component_edges: Vec<Edge>,
    /// The declared structure (AD-594): each `requires` entry and each `layer_order`.
    pub(super) requires: Vec<Require>,
    pub(super) layers: Vec<DeclaredLayerOrder>,
}

#[derive(Serialize, serde::Deserialize, ::schemars::JsonSchema)]
pub(crate) struct TargetEvidence {
    pub(crate) id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) part: Option<String>,
}

#[derive(Serialize, serde::Deserialize, ::schemars::JsonSchema)]
pub(crate) struct TargetHold {
    pub(crate) fact_id: String,
    pub(crate) source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) part: Option<String>,
    pub(crate) evidence: Vec<TargetEvidence>,
    pub(crate) evidence_total: usize,
    pub(crate) evidence_truncated: bool,
}

#[derive(Serialize, serde::Deserialize, ::schemars::JsonSchema)]
pub(crate) struct TargetHolds {
    pub(crate) items: Vec<TargetHold>,
    pub(crate) total: usize,
    pub(crate) truncated: bool,
}

#[derive(Serialize, ::schemars::JsonSchema)]
pub(super) struct Counts {
    pub(super) components: usize,
    pub(super) modules: usize,
    pub(super) edges: usize,
    pub(super) component_edges: usize,
    pub(super) evidence_per_edge: usize,
    pub(super) requires: usize,
    pub(super) layers: usize,
}

#[derive(Serialize, ::schemars::JsonSchema)]
pub(super) struct Component {
    pub(super) id: String,
    pub(super) contract_digest: String,
    pub(super) name: String,
    pub(super) parent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) part: Option<String>,
    pub(super) exact_modules: Vec<String>,
    pub(super) planned: bool,
    /// The declared layer and the declared public surface. Empty when the contract states none.
    pub(super) layer: Option<String>,
    pub(super) public: Vec<String>,
    /// What the component is responsible for, as the contract states it.
    pub(super) responsibilities: Vec<String>,
    /// What the component must not do, as the contract states it.
    pub(super) forbidden_responsibilities: Vec<String>,
    /// The selectors of its planned surface. Empty when the contract states none.
    pub(super) planned_public: Vec<String>,
}

#[derive(Serialize, ::schemars::JsonSchema)]
pub(super) struct Module {
    pub(super) fact_id: String,
    pub(super) evidence_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) part: Option<String>,
    pub(super) name: String,
    pub(super) path: String,
    pub(super) component: Option<String>,
    pub(super) ownership: &'static str,
    /// The language of the collector reply that names the module.
    pub(super) language: Option<&'static str>,
}

impl Topology {
    /// Combine the reported topology of each part, keeping each part's evidence limits.
    pub fn join(
        parts: impl IntoIterator<Item = (String, Option<Self>)>,
        open: Option<&str>,
    ) -> Option<Self> {
        let mut complete = true;
        let mut joined: Option<Self> = None;
        for (part, topology) in parts {
            let Some(mut topology) = topology else {
                complete = false;
                continue;
            };
            topology.qualify_part(&part);
            if let Some(system) = &mut joined {
                system.extend_part(topology);
            } else {
                joined = Some(topology);
            }
        }
        if let Some(system) = &mut joined {
            system.finish_system(complete, open);
        }
        joined
    }

    fn qualify_part(&mut self, part: &str) {
        for component in &mut self.components {
            component.part = Some(part.to_owned());
        }
        for module in &mut self.modules {
            module.part = Some(part.to_owned());
        }
        for edge in self.edges.iter_mut().chain(&mut self.component_edges) {
            edge.part = Some(part.to_owned());
            for fact in &mut edge.facts {
                fact.part = Some(part.to_owned());
            }
            for fact in edge.origin_facts.iter_mut().flatten() {
                fact.part = Some(part.to_owned());
            }
        }
        for layer in &mut self.layers {
            layer.part = Some(part.to_owned());
        }
    }

    fn extend_part(&mut self, part: Self) {
        self.complete &= part.complete;
        self.truncated |= part.truncated;
        self.gaps.extend(part.gaps);
        if let Some(other) = part.target_holds {
            if let Some(holds) = &mut self.target_holds {
                holds.total += other.total;
                holds.truncated |= other.truncated;
                holds.items.extend(other.items);
            } else {
                self.target_holds = Some(other);
            }
        }
        self.components.extend(part.components);
        self.modules.extend(part.modules);
        self.edges.extend(part.edges);
        self.component_edges.extend(part.component_edges);
        self.requires.extend(part.requires);
        self.layers.extend(part.layers);
        self.total.components += part.total.components;
        self.total.modules += part.total.modules;
        self.total.edges += part.total.edges;
        self.total.component_edges += part.total.component_edges;
        self.total.requires += part.total.requires;
        self.total.layers += part.total.layers;
        self.total.evidence_per_edge = self
            .total
            .evidence_per_edge
            .max(part.total.evidence_per_edge);
    }

    fn finish_system(&mut self, all_present: bool, open: Option<&str>) {
        self.complete &= all_present;
        if let Some(reason) = open.filter(|reason| !self.gaps.iter().any(|gap| gap == *reason)) {
            self.gaps.push(reason.to_owned());
            self.complete = false;
        }
        self.apply_budgets();
    }

    pub(super) fn apply_budgets(&mut self) {
        let total = &self.total;
        let budget = &self.budgets;
        self.truncated |= total.components > budget.components
            || total.modules > budget.modules
            || total.edges > budget.edges
            || total.component_edges > budget.component_edges
            || total.evidence_per_edge > budget.evidence_per_edge
            || total.requires > budget.requires
            || total.layers > budget.layers;
        self.complete &= !self.truncated;
        self.components.truncate(budget.components);
        self.modules.truncate(budget.modules);
        self.edges.truncate(budget.edges);
        self.component_edges.truncate(budget.component_edges);
        self.requires.truncate(budget.requires);
        self.layers.truncate(budget.layers);
        if let Some(holds) = &mut self.target_holds {
            holds.truncated |= holds.total > budget.edges;
            holds.items.truncate(budget.edges);
            for hold in &mut holds.items {
                hold.evidence_truncated |= hold.evidence_total > budget.evidence_per_edge;
                hold.evidence.truncate(budget.evidence_per_edge);
            }
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/topology/system_topology_tests.rs"]
mod tests;
