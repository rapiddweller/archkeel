// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The direction rule kinds (slice S5, AD-380): `forbidden_dependency`, `sibling_isolation`,
//! `complete_requires` and `layer_order`.
//!
//! Findings and scope checks share the same rule matchers.
//!
//! Reference engine: `check/evaluation/rules.py:99` `_dependency_violations`, `:1387`
//! `_sibling_violations`, `:1877` `requires_violations` and `:2008` `_layer_order_violations`,
//! with `check/observation.py:612` `_layer_order_evidence` (the contract file that each
//! `layer_order` row cites).

use std::collections::{HashMap, HashSet};

use archkeel_contract::{CompleteRequires, ForbiddenDependency, LayerOrder, SiblingIsolation};
use archkeel_facts::identity::{stable_id, Part as IdPart};
use archkeel_model::{Cause, Import, Input, Model, Part, Reason};

use crate::dependency_match::{
    forbidden as matching_imports, forbidden_chains, named_imports, peers, target_symbol_observed,
    unused_dependency_allowances,
};
use crate::selection::{dependency_sides, UnusedAllowance};
use crate::violation::{Cited, CycleStep, Layered, Violation};

/// The unresolved publication route cited by this import.
pub(crate) fn item_route_hold(import: &Import) -> Reason {
    archkeel_model::Cause::ItemRoute(Box::new(import.held_binding(
        archkeel_model::InterfaceGap::PublicationRoute,
        import.symbol(),
    )))
    .into()
}

/// The violations of a `forbidden_dependency` rule: each direct import, and with `indirect` the
/// chains of the sources that have none (AD-1085).
pub(crate) fn forbidden(
    id: &str,
    rule: &ForbiddenDependency,
    model: &Model,
) -> (Vec<Violation>, Vec<Reason>, Vec<UnusedAllowance>) {
    let names: Vec<_> = named_imports(model, rule).collect();
    let pairs = matching_imports(model, rule, &names);
    let holds = forbidden_holds(model, rule, &pairs);
    let direct = pairs
        .iter()
        .filter(|(_, named)| *named == Some(true))
        .map(|(import, _)| Violation::forbidden(id, import));
    let mut direct = sorted(direct.collect());
    direct.dedup_by(|a, b| a.id() == b.id());
    let chains = if *rule.indirect() {
        forbidden_chains(model, rule)
    } else {
        Default::default()
    };
    let unused = unused_dependency_allowances(model, rule, &names, &chains);
    direct.extend(
        chains
            .iter()
            .filter(|(source, _)| {
                !rule
                    .allowed_sources()
                    .iter()
                    .any(|entry| entry.as_text() == **source)
            })
            .filter_map(|(_, chain)| chained(id, chain)),
    );
    if direct.is_empty() {
        return (direct, holds, unused);
    }
    let owners: HashMap<_, _> = model
        .graph()
        .module_rows()
        .filter_map(|(id, module)| {
            let component = model.component_by_id(model.owner(id)?)?;
            Some((module.name(), component.id().as_text()))
        })
        .collect();
    let owner = |name: &str| owners.get(name).map(|id| (*id).to_owned());
    for violation in &mut direct {
        let Violation::Forbidden { cited, chain, .. } = violation else {
            continue;
        };
        cited.source_component = owner(&cited.source_module);
        cited.target_component = owner(&cited.target_module);
        for step in chain {
            step.from_component = owner(&step.from);
            step.to_component = owner(&step.to);
        }
    }
    (sorted(direct), holds, unused)
}

pub(crate) fn forbidden_holds(
    model: &Model,
    rule: &ForbiddenDependency,
    pairs: &[(&Import, Option<bool>)],
) -> Vec<Reason> {
    let [sources, targets] = dependency_sides(rule, model.contract().components());
    let mut holds = Vec::new();
    if let Some(symbol) = rule.target_symbol() {
        let mut undecided = 0;
        for (import, _) in pairs.iter().filter(|(_, named)| named.is_none()) {
            if import.incomplete_item_route() {
                let hold = item_route_hold(import);
                if !holds.contains(&hold) {
                    holds.push(hold);
                }
            } else {
                undecided += 1;
            }
        }
        if undecided != 0 {
            holds.push(Cause::Undecided(undecided).into());
        } else if holds.is_empty() && !target_symbol_observed(model, &targets, symbol) {
            holds.push(
                Cause::Receipt(
                    "the target symbol is named by no import and declared in no target module",
                )
                .into(),
            );
        }
    }
    if *rule.indirect() && model.is_mount() {
        holds.push(
            Cause::Receipt(
                "an indirect rule reads no module outside the domain of a mounted contract",
            )
            .into(),
        );
    }
    if holds.is_empty()
        && !model
            .graph()
            .module_rows()
            .any(|(id, module)| model.holds(id) && sources.matches(module.name()))
    {
        holds.push(Reason::NoSubjects);
    }
    holds
}

/// The record of one chain: the violation of its first import. `cited` names the two ends of the
/// chain and the evidence of every hop, and `chain` holds the hops (AD-1085).
fn chained(rule: &str, chain: &[&Import]) -> Option<Violation> {
    let (first, last) = (chain.first()?, chain.last()?);
    let mut found = Violation::forbidden(rule, first);
    let hops: Vec<CycleStep> = (chain.iter())
        .map(|import| CycleStep {
            possible: Import::declared(import),
            from: Import::source_module(import).to_owned(),
            to: Import::target_module(import).to_owned(),
            from_component: None,
            to_component: None,
            imports: vec![Import::id(import).to_owned()],
            evidence: Import::evidence(import).to_vec(),
        })
        .collect();
    if let Violation::Forbidden {
        cited,
        symbol,
        under_type_checking,
        chain: slot,
        ..
    } = &mut found
    {
        cited.possible = hops.iter().any(|hop| hop.possible);
        cited.target_module = Import::target_module(last).to_owned();
        cited.evidence = hops.iter().flat_map(|hop| hop.evidence.clone()).collect();
        *symbol = None;
        *under_type_checking = chain.iter().any(|import| import.under_type_checking());
        *slot = hops;
    }
    Some(found)
}

/// The violations of a `sibling_isolation` rule.
pub(crate) fn siblings(id: &str, rule: &SiblingIsolation, model: &Model) -> Vec<Violation> {
    let mut found = sorted(
        peers(model, rule)
            .into_iter()
            .map(|(import, source)| Violation::peer(id, source, import))
            .collect(),
    );
    found.dedup_by(|a, b| a.id() == b.id());
    found
}

/// The violations and unresolved crossings of a `complete_requires` rule.
pub(crate) fn requires(
    id: &str,
    rule: &CompleteRequires,
    model: &Model,
) -> (Vec<Violation>, Vec<Reason>) {
    let crossings = crate::requires::crossings(model, rule);
    let mut publication = false;
    let mut undecided = 0;
    for crossing in crossings
        .iter()
        .filter(|crossing| crossing.permission.is_none())
    {
        if crossing.import.selected_impl() {
            publication = true;
        } else {
            undecided += 1;
        }
    }
    let holds = publication
        .then(|| Cause::published_impl().into())
        .into_iter()
        .chain((undecided != 0).then(|| Cause::Undecided(undecided).into()))
        .collect();
    let violations = sorted(
        crossings
            .into_iter()
            .filter(|crossing| crossing.permission == Some(false))
            .map(|crossing| {
                let target = crossing.target.label();
                let has_grant = crate::requires::has_grant(crossing.source, crossing.target);
                let (id, rule, cited) = Cited::of(id, crossing.import);
                Violation::Unrequired {
                    id,
                    rule,
                    cited,
                    source_component: crossing.source.label().as_text().to_owned(),
                    target_component: target.as_text().to_owned(),
                    has_grant,
                    symbol: crossing.import.symbol().map(str::to_owned),
                }
            })
            .collect(),
    );
    (violations, holds)
}

/// The violations of a `layer_order` rule: each first `requires` entry of a selected source that
/// points to a component of an outer layer. A row cites the contract file; without its source the
/// reference engine drops the rows and gives UNKNOWN, so the rule has the named part.
pub(crate) fn layers(id: &str, rule: &LayerOrder, model: &Model) -> crate::violation::Check {
    let contract = model.contract();
    // `{layer: index}`: a repeated layer keeps its last index.
    let order: HashMap<&str, usize> = rule
        .layers()
        .iter()
        .enumerate()
        .map(|(index, layer)| (layer.as_str(), index))
        .collect();
    let by_label: HashMap<&str, &archkeel_contract::Component> = contract
        .components()
        .iter()
        .map(|component| (component.label().as_text(), component))
        .collect();
    // AD-385: the receipt and each row of an inside rule cite the inside contract file.
    if model.is_mount() {
        return crate::violation::Check {
            holds: vec![Part::MountedLayerOrder.into()],
            ..Default::default()
        };
    }
    let receipt = stable_id("RULE-EVALUATION", &[IdPart::Text("root"), IdPart::Text(id)]);
    let mut found = Vec::new();
    let mut holds = Vec::new();
    for source in contract.components() {
        let selected = rule
            .components()
            .as_ref()
            .is_none_or(|labels| labels.contains(source.label()));
        let Some((source_layer, &inner)) = source
            .layer()
            .as_deref()
            .and_then(|layer| order.get(layer).map(|index| (layer, index)))
        else {
            continue;
        };
        if !selected {
            continue;
        }
        let mut seen: HashSet<&str> = HashSet::new();
        for entry in source.requires().iter().flatten() {
            let label = entry.component().as_text();
            if !seen.insert(label) {
                continue;
            }
            // The parser refuses a `requires` entry of an unknown label (`codec_contract.py:411`).
            let Some(target) = by_label.get(label) else {
                holds.push(Reason::MissingInput(Input::Contract));
                continue;
            };
            let Some((target_layer, &outer)) = target
                .layer()
                .as_deref()
                .and_then(|layer| order.get(layer).map(|index| (layer, index)))
            else {
                continue;
            };
            if inner >= outer {
                continue;
            }
            let digest = contract.digest().as_text();
            let evidence = model.graph().settings().contract_evidence(digest);
            let Some(evidence) = evidence else {
                holds.push(Part::ContractSource.into());
                continue;
            };
            let parts = [id, source.id().as_text(), target.id().as_text()].map(IdPart::Text);
            let mut provenance = source.provenance().clone();
            provenance.sort();
            found.push(Violation::OuterLayer(Box::new(Layered {
                id: stable_id("VIO-LAYER", &parts),
                rule: id.to_owned(),
                receipt: receipt.clone(),
                evidence: evidence.to_owned(),
                provenance,
                source_component: source.label().as_text().to_owned(),
                target_component: label.to_owned(),
                source_layer: source_layer.to_owned(),
                target_layer: target_layer.to_owned(),
                rationale: entry.rationale().clone(),
            })));
        }
    }
    crate::violation::Check {
        violations: sorted(found),
        holds,
    }
}

fn sorted(mut violations: Vec<Violation>) -> Vec<Violation> {
    violations.sort_by(|a, b| a.id().cmp(b.id()));
    violations
}
