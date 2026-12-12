// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The component pairs of the root contract and of the code (AD-466).
//!
//! Reference engine: `check/validation/closed_world.py` (`observed_component_edges`,
//! `target_component_edges`, `closed_world_diagnostics`) and `ir/decisions.py`
//! (`open_decision_summary`). A pair is decided only by a whole-package module rule whose source
//! and target each name a package of exactly one component label (`component_pair`).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use archkeel_contract::{Component, ForbiddenDependency, Rule, SelectorMatch, TargetKind};
use archkeel_model::{in_scope, Model};

/// A component pair: the source label and the target label.
pub(crate) type Pair = (String, String);

/// One pair finding: the code, the subject and the claim.
pub(crate) type Finding = (archkeel_facts::reason::GapKind, String, String);

/// The component that a whole-scope selector names: the one component whose claimed modules are
/// exactly the scanned modules below the selector. A directory node claims the modules of its
/// directory (S5a), so this is the same selection that the rules already use.
fn component_of<'a>(
    modules: &[&str],
    components: &[(&'a Component, BTreeSet<&str>)],
    scope: &str,
) -> Option<&'a Component> {
    let selected: BTreeSet<&str> = modules
        .iter()
        .copied()
        .filter(|name| in_scope(name, scope))
        .collect();
    if selected.is_empty() {
        return None;
    }
    let mut found = components
        .iter()
        .filter(|(_, claimed)| *claimed == selected)
        .map(|(component, _)| *component);
    let first = found.next()?;
    found.next().is_none().then_some(first)
}

fn is_whole(rule: &ForbiddenDependency) -> bool {
    rule.target_symbol().is_none()
        && *rule.source_match() == SelectorMatch::Prefix
        && *rule.target_match() == SelectorMatch::Prefix
        && *rule.target_kind() == TargetKind::Module
}

/// The pairs that the forbidden rules decide, with repeats, in rule order.
fn decided(model: &Model, rules: &[Rule]) -> Vec<Pair> {
    let modules: Vec<&str> = model
        .graph()
        .module_rows()
        .map(|(_, module)| module.name())
        .collect();
    let components: Vec<(&Component, BTreeSet<&str>)> = model
        .component_rows()
        .map(|component| {
            let claimed = component
                .exact_modules()
                .iter()
                .map(|module| module.as_text())
                .collect();
            (component, claimed)
        })
        .collect();
    let mut resolved: HashMap<&str, Option<&Component>> = HashMap::new();
    let mut resolve = |scope| {
        *resolved
            .entry(scope)
            .or_insert_with(|| component_of(&modules, &components, scope))
    };
    rules
        .iter()
        .filter_map(|rule| match rule {
            Rule::ForbiddenDependency(rule) if is_whole(rule) => Some((
                resolve(rule.source().as_text())?,
                resolve(rule.target().as_text())?,
            )),
            _ => None,
        })
        .map(|(source, target)| {
            (
                source.label().as_text().to_owned(),
                target.label().as_text().to_owned(),
            )
        })
        .collect()
}

fn repeated(items: &[Pair]) -> BTreeSet<Pair> {
    let mut counts: BTreeMap<&Pair, usize> = BTreeMap::new();
    for item in items {
        *counts.entry(item).or_default() += 1;
    }
    counts
        .into_iter()
        .filter(|(_, count)| *count > 1)
        .map(|(item, _)| item.clone())
        .collect()
}

/// The pairs that a component grants (`requires`) and that a forbidden rule forbids: the contract
/// contradicts itself (`closed_world.observed_forbidden`), and the pairs that two rules forbid
/// (`closed_world.duplicate`).
pub(crate) fn closed_world(model: &Model) -> Vec<Finding> {
    let forbidden_items = decided(model, model.contract().rules());
    let forbidden: BTreeSet<Pair> = forbidden_items.iter().cloned().collect();
    let granted: BTreeSet<Pair> = model
        .component_rows()
        .flat_map(|component| {
            component.requires().iter().flatten().map(|entry| {
                (
                    component.label().as_text().to_owned(),
                    entry.component().as_text().to_owned(),
                )
            })
        })
        .collect();
    let groups = [
        (
            archkeel_facts::reason::GapKind::ClosedWorldObservedForbidden,
            granted
                .intersection(&forbidden)
                .cloned()
                .collect::<BTreeSet<_>>(),
            "A component dependency is granted and also forbidden.",
        ),
        (
            archkeel_facts::reason::GapKind::ClosedWorldDuplicate,
            repeated(&forbidden_items),
            "The component pair has duplicate forbidden_dependency rules.",
        ),
    ];
    let mut found = Vec::new();
    for (code, pairs, claim) in groups {
        for (source, target) in pairs {
            found.push((code, format!("{source} -> {target}"), claim.to_owned()));
        }
    }
    found
}

#[cfg(test)]
#[path = "hygiene_pairs_tests.rs"]
mod tests;
