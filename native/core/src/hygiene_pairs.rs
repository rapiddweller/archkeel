// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The component pairs of the root contract and of the code (AD-466).
//!
//! Reference engine: `check/validation/closed_world.py` (`observed_component_edges`,
//! `target_component_edges`, `closed_world_diagnostics`) and `ir/decisions.py`
//! (`open_decision_summary`). A pair is decided only by a whole-package module rule whose source
//! and target each name a package of exactly one component label (`component_pair`).

use std::collections::{BTreeMap, BTreeSet};

use archkeel_contract::{
    Component, Contract, ForbiddenDependency, Rule, SelectorMatch, TargetKind,
};
use archkeel_model::{claims, Graph};

use crate::hygiene_graph::Pair;

/// One pair finding: the code, the subject and the claim.
pub(crate) type Finding = (archkeel_facts::reason::GapKind, String, String);

/// The label of the one component that claims `module`, or `None` for zero or many.
fn owner<'c>(components: &'c [Component], module: &str) -> Option<&'c str> {
    let mut owners = components.iter().filter(|c| claims(c, module));
    match (owners.next(), owners.next()) {
        (Some(component), None) => Some(component.label().as_text()),
        _ => None,
    }
}

/// The component edges of the imports of the code (`observed_component_edges`).
pub(crate) fn observed(contract: &Contract, graph: &Graph) -> BTreeSet<Pair> {
    let components = contract.components();
    graph
        .imports()
        .iter()
        .filter(|import| !import.declared())
        .filter_map(|import| {
            let source = owner(components, import.source_module())?;
            let target = owner(components, import.target_module())?;
            (source != target).then(|| (source.to_owned(), target.to_owned()))
        })
        .collect()
}

/// The component pair of each module pair `(source, target)` that two different components own and
/// that the code does not show as an edge, with the source module.
fn unobserved<'a>(
    contract: &Contract,
    observed: &BTreeSet<Pair>,
    gaps: impl Iterator<Item = (&'a str, &'a str)>,
) -> Vec<(Pair, &'a str)> {
    let components = contract.components();
    let mut found = Vec::new();
    for (source, target) in gaps {
        if let (Some(from), Some(to)) = (owner(components, source), owner(components, target)) {
            let pair = (from.to_owned(), to.to_owned());
            if from != to && !observed.contains(&pair) {
                found.push((pair, source));
            }
        }
    }
    found
}

/// The component edges that only a dropped pair gap names (#1021): the contract allows the pair
/// and the collector could not tell whether the call reaches it. Such an edge is neither observed
/// nor absent. The value is the module of the call. An edge that the code also observes is not in
/// the map.
pub(crate) fn unconfirmed<'a>(
    contract: &Contract,
    observed: &BTreeSet<Pair>,
    dropped: impl Iterator<Item = (&'a str, &'a str)>,
) -> BTreeMap<Pair, String> {
    let mut held = BTreeMap::new();
    for (pair, source) in unobserved(contract, observed, dropped) {
        held.entry(pair).or_insert_with(|| source.to_owned());
    }
    held
}

/// The component edges that only compiler facts can confirm (AD-1212): a pair gap of an executed
/// impl joins a module of each component, and the code shows no edge. A scan with facts has none.
pub(crate) fn compiler_only<'a>(
    contract: &Contract,
    observed: &BTreeSet<Pair>,
    execution: impl Iterator<Item = (&'a str, &'a str)>,
) -> BTreeSet<Pair> {
    let found = unobserved(contract, observed, execution);
    found.into_iter().map(|(pair, _)| pair).collect()
}

/// The pair that a whole-package rule decides (`component_pair`).
fn pair(components: &[Component], source: &str, target: &str) -> Option<Pair> {
    let labels = |name: &str| -> BTreeSet<&str> {
        components
            .iter()
            .filter(|c| c.packages().iter().any(|p| p.as_text() == name))
            .map(|c| c.label().as_text())
            .collect()
    };
    let (sources, targets) = (labels(source), labels(target));
    match (sources.iter().next(), targets.iter().next()) {
        (Some(s), Some(t)) if sources.len() == 1 && targets.len() == 1 => {
            Some(((*s).to_owned(), (*t).to_owned()))
        }
        _ => None,
    }
}

fn whole(rule: &ForbiddenDependency) -> bool {
    rule.target_symbol().is_none()
        && *rule.source_match() == SelectorMatch::Prefix
        && *rule.target_match() == SelectorMatch::Prefix
        && *rule.target_kind() == TargetKind::Module
}

/// The pairs that the forbidden and the allowed rules decide, with repeats, in rule order.
fn decided(contract: &Contract) -> (Vec<Pair>, Vec<Pair>) {
    let components = contract.components();
    let (mut forbidden, mut allowed) = (Vec::new(), Vec::new());
    for rule in contract.rules() {
        match rule {
            Rule::ForbiddenDependency(rule) if whole(rule) => {
                let found = pair(components, rule.source().as_text(), rule.target().as_text());
                forbidden.extend(found);
            }
            Rule::AllowedDependency(rule) => {
                let found = pair(components, rule.source().as_text(), rule.target().as_text());
                allowed.extend(found);
            }
            _ => {}
        }
    }
    (forbidden, allowed)
}

/// The pairs that the contract permits: each `requires` entry and each allowed pair
/// (`target_component_edges`).
pub(crate) fn permitted(contract: &Contract) -> BTreeSet<Pair> {
    let requires = contract.components().iter().flat_map(|component| {
        let source = component.label().as_text();
        component
            .requires()
            .iter()
            .flatten()
            .map(move |entry| (source.to_owned(), entry.component().as_text().to_owned()))
    });
    requires.chain(decided(contract).1).collect()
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

/// The closed-world findings of the root contract and the observed edges
/// (`closed_world_diagnostics`).
pub(crate) fn closed_world(
    contract: &Contract,
    observed: &BTreeSet<Pair>,
) -> (Option<(&'static str, String, String)>, Vec<Finding>) {
    let (forbidden_items, allowed_items) = decided(contract);
    let forbidden: BTreeSet<Pair> = forbidden_items.iter().cloned().collect();
    let allowed: BTreeSet<Pair> = allowed_items.iter().cloned().collect();
    let open = open(contract, &forbidden, &allowed);
    let mut found: Vec<Finding> = Vec::new();
    let groups = [
        (
            archkeel_facts::reason::GapKind::ClosedWorldObservedForbidden,
            observed.intersection(&forbidden).cloned().collect(),
            "An observed component dependency is also forbidden.",
        ),
        (
            archkeel_facts::reason::GapKind::ClosedWorldDuplicate,
            repeated(&forbidden_items),
            "The component pair has duplicate forbidden_dependency rules.",
        ),
        (
            archkeel_facts::reason::GapKind::ClosedWorldDuplicate,
            repeated(&allowed_items),
            "The component pair has duplicate allowed_dependency rules.",
        ),
        (
            archkeel_facts::reason::GapKind::DecisionConflict,
            allowed
                .intersection(&forbidden)
                .cloned()
                .collect::<BTreeSet<_>>(),
            "The component pair has both an allowed_dependency and a forbidden_dependency rule.",
        ),
    ];
    for (code, pairs, claim) in groups {
        for (source, target) in pairs {
            found.push((code, format!("{source} -> {target}"), claim.to_owned()));
        }
    }
    (open, found)
}

/// The ordered pairs of distinct labels that no whole-package rule decides, as `a -> b`, for the
/// stable key of `decision.open` (AD-546). The display row sums them, and a sum moves with each
/// decision, so the key names each pair. A contract with `complete_requires` has none.
pub(crate) fn open_parts(contract: &Contract) -> Vec<String> {
    if contract
        .rules()
        .iter()
        .any(|rule| matches!(rule, Rule::CompleteRequires(_)))
    {
        return Vec::new();
    }
    let (forbidden, allowed) = decided(contract);
    let decided: BTreeSet<Pair> = forbidden.into_iter().chain(allowed).collect();
    let labels: BTreeSet<&str> = contract
        .components()
        .iter()
        .map(|c| c.label().as_text())
        .collect();
    let mut pairs = Vec::new();
    for source in &labels {
        for target in &labels {
            let pair = ((*source).to_owned(), (*target).to_owned());
            if source != target && !decided.contains(&pair) {
                pairs.push(format!("{source} -> {target}"));
            }
        }
    }
    pairs
}

/// The open decisions of a contract without `complete_requires`: each ordered pair of distinct
/// labels that no whole-package rule decides (`open_decision_summary`).
fn open(
    contract: &Contract,
    forbidden: &BTreeSet<Pair>,
    allowed: &BTreeSet<Pair>,
) -> Option<(&'static str, String, String)> {
    if contract
        .rules()
        .iter()
        .any(|rule| matches!(rule, Rule::CompleteRequires(_)))
    {
        return None;
    }
    let labels: BTreeSet<&str> = contract
        .components()
        .iter()
        .map(|c| c.label().as_text())
        .collect();
    let decided = forbidden
        .union(allowed)
        .filter(|(s, t)| s != t && labels.contains(s.as_str()) && labels.contains(t.as_str()))
        .count();
    let count = labels
        .len()
        .saturating_mul(labels.len().saturating_sub(1))
        .saturating_sub(decided);
    (count > 0).then(|| {
        let plural = if count == 1 { "" } else { "s" };
        (
            "decision.open",
            format!("{count} open dependency decision{plural}"),
            "Component dependency directions remain undecided.".to_owned(),
        )
    })
}
