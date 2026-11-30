// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Displays the path of each cycle and the declarations behind its steps.

use std::collections::BTreeSet;

use archkeel_eval::{CycleStep, Cyclic};
use archkeel_model::Applied;
use serde::Serialize;

use super::limits::{MAX_CYCLES, MAX_EVIDENCE, MAX_STEPS};

/// One step of a cycle path.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
struct Step {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    possible: bool,
    from: String,
    to: String,
    from_component: Option<String>,
    to_component: Option<String>,
    imports: usize,
    /// The declared edges of the step: the declaration, the module of its site and the module that
    /// it may load (AD-1057).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    declared: Vec<DeclaredEdge>,
    evidence: Vec<String>,
    evidence_total: usize,
}

/// One possible import that a declaration supplies to a cycle step.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
struct DeclaredEdge {
    declaration: String,
    source: String,
    target: String,
}

/// One cycle: its members and one closed path through them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
struct CyclePath {
    id: String,
    /// The position of the violation in `details` of the rule.
    index: usize,
    members: Vec<String>,
    path: Vec<Step>,
    steps_total: usize,
    truncated: bool,
}

/// The cycles of one rule.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub(super) struct Cycles {
    total: usize,
    truncated: bool,
    items: Vec<CyclePath>,
}

impl Cycles {
    pub(super) fn of<'a>(
        cycles: impl Iterator<Item = (usize, &'a Cyclic)>,
        applied: &[Applied],
    ) -> Option<Self> {
        let items: Vec<_> = cycles
            .map(|(index, cycle)| cycle_path(index, cycle, applied))
            .collect();
        let total = items.len();
        (total > 0).then(|| Self {
            total,
            truncated: total > MAX_CYCLES,
            items: items.into_iter().take(MAX_CYCLES).collect(),
        })
    }

    pub(super) fn declarations(&self) -> Vec<String> {
        let steps = self.items.iter().flat_map(|item| &item.path);
        let ids: BTreeSet<String> = steps
            .flat_map(|step| step.declared.iter().map(|edge| edge.declaration.clone()))
            .collect();
        ids.into_iter().collect()
    }
}

fn cycle_path(index: usize, cycle: &Cyclic, applied: &[Applied]) -> CyclePath {
    let steps_total = cycle.path.len();
    CyclePath {
        id: cycle.id.clone(),
        index,
        members: cycle.members.clone(),
        path: (cycle.path.iter().take(MAX_STEPS))
            .map(|each| step(each, applied))
            .collect(),
        steps_total,
        truncated: steps_total > MAX_STEPS,
    }
}

/// The declared edges behind the imports of a step: a declared import has the id that its
/// declaration gives it, so the join needs no module name.
fn declared_edges(step: &CycleStep, applied: &[Applied]) -> Vec<DeclaredEdge> {
    let edges = applied
        .iter()
        .flat_map(|site| site.edges.iter().map(move |edge| (site, edge)));
    let used = edges.filter(|(_, (_, id))| step.imports.contains(id));
    let edge = |(site, (target, _)): (&Applied, &(String, String))| DeclaredEdge {
        declaration: site.id.clone(),
        source: site.module.clone(),
        target: target.clone(),
    };
    used.map(edge).collect()
}

fn step(step: &CycleStep, applied: &[Applied]) -> Step {
    Step {
        declared: declared_edges(step, applied),
        possible: step.possible,
        from: step.from.clone(),
        to: step.to.clone(),
        from_component: step.from_component.clone(),
        to_component: step.to_component.clone(),
        imports: step.imports.len(),
        evidence: step.evidence.iter().take(MAX_EVIDENCE).cloned().collect(),
        evidence_total: step.evidence.len(),
    }
}
