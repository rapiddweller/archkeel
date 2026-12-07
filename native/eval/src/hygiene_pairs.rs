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

/// A component pair: the source label and the target label.
pub(crate) type Pair = (String, String);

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
