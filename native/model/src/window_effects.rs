// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Prove which rule readings a bounded execution window cannot change (AD-1860).

use std::collections::{BTreeMap, HashSet};

use archkeel_contract::{head_of, Rule};

use crate::direction::{port_judged, Judged};
use crate::model::{Model, PairWindowEffect};
use crate::ownership::owner_of;
use crate::pair_gaps::{reads, PairGap, Reads};

pub(crate) fn effects(model: &Model) -> &BTreeMap<String, PairWindowEffect> {
    model.pair_window_effects.get_or_init(|| analyze(model))
}

fn analyze(model: &Model) -> BTreeMap<String, PairWindowEffect> {
    let pairs = Model::pairs(model);
    let graph = Model::graph(model);
    let candidates: Vec<_> = pairs
        .kept
        .iter()
        .chain(&pairs.dropped)
        .filter(|gap| graph.windows().contains_key(&gap.id))
        .collect();
    if candidates.is_empty() {
        return BTreeMap::new();
    }
    let mut effects: BTreeMap<String, PairWindowEffect> = BTreeMap::new();
    for gap in candidates.iter().filter(|gap| model.selects(&gap.source)) {
        let effect = effects.entry(gap.id.clone()).or_default();
        effect.unproven |= !gap.execution || !gap.observed || gap.owned != [true; 2];
    }
    for rule in Model::contract(model).rules() {
        if !matches!(rule, Rule::AllowedDependency(_)) {
            record_reading(model, rule, &candidates, &mut effects);
        }
    }
    effects
}

fn record_reading(
    model: &Model,
    rule: &Rule,
    candidates: &[&PairGap],
    effects: &mut BTreeMap<String, PairWindowEffect>,
) {
    let contract = Model::contract(model);
    let id = head_of(rule).id().as_text();
    let reading = reads(rule, contract.components(), contract.rules());
    let public_targets = match rule {
        Rule::UnusedPublic(public) if crate::gap_effects::held(model, rule).is_none() => {
            crate::published::window_targets_without_door_users(model, public)
        }
        _ => None,
    };
    let graph = Model::graph(model);
    let cycle_rule = matches!(reading, Reads::Cycles(_));
    let unbounded_cycle = cycle_rule
        && (crate::gap_effects::window_ids(model, rule).next().is_some()
            || crate::scope_receipt::dynamic_imports(model, rule)
                .any(|id| graph.windows().contains_key(id)));
    for gap in candidates {
        let outside = !model.selects(&gap.source);
        if outside && !(cycle_rule && (unbounded_cycle || gap.holds(&reading))) {
            continue;
        }
        let effect = effects.entry(gap.id.clone()).or_default();
        let reading_effect = if outside {
            Some(None)
        } else if effect.unproven {
            gap.holds(&reading).then_some(None)
        } else {
            read_effect(
                model,
                gap,
                &reading,
                rule,
                public_targets.as_ref(),
                unbounded_cycle,
            )
        };
        let Some(proof) = reading_effect else {
            continue;
        };
        let found = effect.rules.entry(id.to_owned()).or_insert(proof);
        if proof.is_none() {
            *found = None;
        }
    }
}

/// No entry means the rule does not read this edge. An entry without a proof stays open.
fn read_effect(
    model: &Model,
    gap: &PairGap,
    reading: &Reads<'_>,
    rule: &Rule,
    public_targets: Option<&HashSet<&str>>,
    unbounded_cycle: bool,
) -> Option<Option<&'static str>> {
    match rule {
        Rule::CompleteRequires(_) => Some(permission(model, gap)),
        Rule::UnusedPublic(_) => Some(
            public_targets
                .is_some_and(|targets| !targets.contains(gap.target.as_str()))
                .then_some("Every public item this window can use has a written user."),
        ),
        Rule::InterfaceBoundary(_) => {
            Some((!gap.holds(reading)).then_some("Execution alone adds no written name."))
        }
        Rule::NoComponentCycles(_) => Some(
            (!unbounded_cycle && !gap.holds(reading))
                .then_some("No return path can close a cycle in this rule's scope."),
        ),
        _ => gap.holds(reading).then_some(None),
    }
}

fn permission(model: &Model, gap: &PairGap) -> Option<&'static str> {
    let components = Model::components(model);
    let source = owner_of(components, &gap.source)?;
    let target = owner_of(components, &gap.target)?;
    if source == target {
        return Some("Both modules have the same component owner.");
    }
    let from = components.get(source)?;
    let to = components.get(target)?;
    let entries = from.requires().iter().flatten();
    let ports = entries
        .filter(|entry| entry.component() == to.label())
        .flat_map(|entry| entry.through());
    // A pair gap identifies the implementation module but proves no symbol.
    let permitted = ports
        .into_iter()
        .any(|port| port_judged(port.as_text(), &gap.target, None, false) == Judged::Pass);
    permitted.then_some("The implementation module is inside the declared through port.")
}

pub(crate) fn reads_window(model: &Model, gap: &PairGap, reading: &Reads<'_>, rule: &Rule) -> bool {
    effects(model).get(&gap.id).map_or_else(
        || model.selects(&gap.source) && gap.holds(reading),
        |effect| {
            effect
                .rules
                .get(head_of(rule).id().as_text())
                .is_some_and(Option::is_none)
        },
    )
}

pub(crate) fn keeps_pair(model: &Model, gap: &PairGap) -> bool {
    if has_uml(model) || !Model::graph(model).windows().contains_key(&gap.id) {
        return true;
    }
    effects(model)
        .get(&gap.id)
        .map_or_else(|| model.selects(&gap.source), PairWindowEffect::open)
}

pub(crate) fn has_uml(model: &Model) -> bool {
    model
        .contract()
        .declarations()
        .as_ref()
        .is_some_and(|declarations| declarations.uml().is_some())
}

#[cfg(test)]
#[path = "window_effects_tests.rs"]
mod tests;
