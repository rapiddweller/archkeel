// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Join typed topology projections before a system is published.

use std::collections::BTreeSet;

use super::Topology;

impl Topology {
    /// The original import facts cited by the published edges.
    pub fn cited_facts(&self) -> impl Iterator<Item = &str> {
        self.edges
            .iter()
            .chain(&self.component_edges)
            .flat_map(|edge| &edge.facts)
            .map(|fact| fact.id.as_str())
    }

    /// Combine the reported topology of each part, keeping each part's evidence limits.
    pub fn join(
        parts: impl IntoIterator<Item = (String, Option<Self>)>,
        open: Option<&str>,
    ) -> Result<Option<Self>, String> {
        let mut complete = true;
        let mut joined: Option<Self> = None;
        for (part, topology) in parts {
            let Some(mut topology) = topology else {
                complete = false;
                continue;
            };
            for component in &mut topology.components {
                component.part = Some(part.clone());
            }
            for module in &mut topology.modules {
                module.part = Some(part.clone());
            }
            for fact in topology
                .edges
                .iter_mut()
                .chain(&mut topology.component_edges)
                .flat_map(|edge| &mut edge.facts)
            {
                fact.part = Some(part.clone());
            }
            for layer in &mut topology.layers {
                layer.part = Some(part.clone());
            }
            if let Some(system) = &mut joined {
                system.extend_part(topology);
            } else {
                joined = Some(topology);
            }
        }
        if let Some(system) = &mut joined {
            system.finish_system(complete, open)?;
        }
        Ok(joined)
    }

    fn extend_part(&mut self, part: Self) {
        self.complete &= part.complete;
        self.truncated |= part.truncated;
        self.gaps.extend(part.gaps);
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

    fn finish_system(&mut self, all_present: bool, open: Option<&str>) -> Result<(), String> {
        unique(
            self.components.iter().map(|row| row.id.as_str()),
            "component",
        )?;
        unique(self.modules.iter().map(|row| row.name.as_str()), "module")?;
        self.complete &= all_present;
        if let Some(reason) = open.filter(|reason| !self.gaps.iter().any(|gap| gap == *reason)) {
            self.gaps.push(reason.to_owned());
            self.complete = false;
        }
        self.apply_budgets();
        Ok(())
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
    }
}

fn unique<'a>(ids: impl Iterator<Item = &'a str>, kind: &str) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    for id in ids {
        if !seen.insert(id) {
            return Err(format!("system: two parts name the {kind} {id}"));
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "system_topology_tests.rs"]
mod tests;
