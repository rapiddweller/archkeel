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

use archkeel_contract::{Contract, Rule};
use archkeel_model::Model;

use crate::hygiene_graph::Pair;

/// One pair finding: the code, the subject and the claim.
pub(crate) type Finding = (archkeel_facts::reason::GapKind, String, String);

/// The component edges of the imports of the code (`observed_component_edges`).
pub(crate) fn observed(model: &Model) -> BTreeSet<Pair> {
    model
        .observed_crossings()
        .filter(|crossing| !crossing.import.declared())
        .map(|crossing| {
            (
                crossing.source.label().as_text().to_owned(),
                crossing.target.label().as_text().to_owned(),
            )
        })
        .filter(|(source, target)| source != target)
        .collect()
}

/// The component edges that only a dropped pair gap names (#1021): the contract allows the pair
/// and the collector could not tell whether the call reaches it. Such an edge is neither observed
/// nor absent. The value is the module of the call. An edge that the code also observes is not in
/// the map.
pub(crate) fn unconfirmed(model: &Model, observed: &BTreeSet<Pair>) -> BTreeMap<Pair, String> {
    let mut held = BTreeMap::new();
    for gap in model
        .pairs()
        .iter()
        .filter(|gap| crate::requires::pair_dropped(model, gap))
    {
        let [Some(from), Some(to)] = gap.owners.map(|owner| {
            model
                .component_by_id(owner?)
                .map(|component| component.label().as_text())
        }) else {
            continue;
        };
        let pair = (from.to_owned(), to.to_owned());
        if from != to && !observed.contains(&pair) {
            held.entry(pair).or_insert_with(|| gap.source.clone());
        }
    }
    held
}

/// The pairs that the forbidden rules decide, with repeats, in rule order.
fn decided(contract: &Contract) -> Vec<Pair> {
    let components = contract.components();
    contract
        .rules()
        .iter()
        .filter_map(|rule| match rule {
            Rule::ForbiddenDependency(rule) => crate::selection::dependency_pair(rule, components)
                .map(|[source, target]| {
                    (
                        source.label().as_text().to_owned(),
                        target.label().as_text().to_owned(),
                    )
                }),
            _ => None,
        })
        .collect()
}

/// The declared grant pairs for the target graph. A pair alone authorizes no import.
pub(crate) fn declared_grants(contract: &Contract) -> BTreeSet<Pair> {
    let requires = contract.components().iter().flat_map(|component| {
        let source = component.label().as_text();
        component
            .requires()
            .iter()
            .flatten()
            .map(move |entry| (source.to_owned(), entry.component().as_text().to_owned()))
    });
    requires.collect()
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
) -> (Option<String>, Vec<Finding>) {
    let forbidden_items = decided(contract);
    let forbidden: BTreeSet<Pair> = forbidden_items.iter().cloned().collect();
    let pairs = open_parts(contract, &forbidden);
    let count = pairs.len();
    let open = (count > 0).then(|| {
        let plural = if count == 1 { "" } else { "s" };
        format!(
            "{count} open dependency decision{plural}: Component dependency directions remain undecided. {}",
            pairs.join(", ")
        )
    });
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
fn open_parts(contract: &Contract, decided: &BTreeSet<Pair>) -> Vec<String> {
    if contract
        .rules()
        .iter()
        .any(|rule| matches!(rule, Rule::CompleteRequires(_)))
    {
        return Vec::new();
    }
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

#[cfg(test)]
#[path = "hygiene_pairs_tests.rs"]
mod tests;
