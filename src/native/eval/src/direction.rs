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

use crate::cited::Cited;
use crate::crossing::{Crossing, Permission, PortQuery};
use crate::decide::{AccessDecision, AccessVerdict};
use crate::dependency_match::{
    forbidden_chains, named_imports, peers, target_symbol_observed, unused_dependency_allowances,
};
use crate::selection::{dependency_sides, UnusedAllowance};
use crate::violation::{CycleStep, Layered, Violation};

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
    let mut pairs = named_imports(model, rule);
    let chains = if *rule.indirect() {
        forbidden_chains(model, rule)
    } else {
        Default::default()
    };
    let unused = unused_dependency_allowances(model, rule, &pairs, &chains);
    let allowed = |source: &str| rule.allowed_sources().iter().any(|a| a.as_text() == source);
    pairs.retain(|(import, _)| !allowed(import.source_module()));
    let holds = forbidden_holds(model, rule, &pairs);
    let direct = pairs
        .iter()
        .filter(|(_, named)| *named == Some(true))
        .map(|(import, _)| Violation::forbidden(id, import));
    let mut direct = sorted(direct.collect());
    direct.dedup_by(|a, b| a.id() == b.id());
    direct.extend(
        chains
            .iter()
            .filter(|(source, _)| !allowed(source))
            .filter_map(|(_, chain)| chained(id, chain)),
    );
    if direct.is_empty() {
        return (direct, holds, unused);
    }
    let owners = model.module_owners();
    let owner = |name: &str| {
        let component = model.component_by_id(*owners.get(name)?)?;
        Some(component.id().as_text().to_owned())
    };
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

fn push_once(holds: &mut Vec<Reason>, hold: Reason) {
    if !holds.contains(&hold) {
        holds.push(hold);
    }
}

pub(crate) fn forbidden_holds(
    model: &Model,
    rule: &ForbiddenDependency,
    pairs: &[(&Import, Option<bool>)],
) -> Vec<Reason> {
    let [sources, targets] = dependency_sides(rule);
    let mut holds = Vec::new();
    if let Some(symbol) = rule.target_symbol() {
        let mut undecided = 0;
        for (import, _) in pairs.iter().filter(|(_, named)| named.is_none()) {
            if import.incomplete_item_route() {
                push_once(&mut holds, item_route_hold(import));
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
    if !model
        .graph()
        .module_rows()
        .any(|(_, module)| sources.matches(module.name()))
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

/// Evaluated result of a `complete_requires` rule including per-access decisions.
pub(crate) struct RequiresOutcome {
    pub(crate) violations: Vec<Violation>,
    pub(crate) holds: Vec<Reason>,
    pub(crate) written_holds: Vec<Reason>,
    pub(crate) access_decisions: Vec<AccessDecision>,
}

/// The violations and unresolved crossings of a `complete_requires` rule.
pub(crate) fn requires(
    id: &str,
    rule: &CompleteRequires,
    full_rule: &archkeel_contract::Rule,
    model: &Model,
    scope: &crate::proof::Scope,
) -> RequiresOutcome {
    let (crossings, written_holds) = crate::written_coverage::assess_crossings(
        model,
        full_rule,
        scope,
        crate::requires::crossings(model, rule),
    );
    let mut publication = false;
    let mut undecided = 0;
    for crossing in crossings
        .iter()
        .filter(|crossing| crossing.permission.verdict().is_none() && !crossing.from_written_doors)
    {
        if crossing.import.selected_impl() {
            publication = true;
        } else {
            undecided += 1;
        }
    }
    let mut holds: Vec<Reason> = publication
        .then(|| Cause::published_impl().into())
        .into_iter()
        .chain((undecided != 0).then(|| Cause::Undecided(undecided).into()))
        .collect();
    let mut violations: Vec<Violation> = crossings
        .iter()
        .filter(|crossing| crossing.permission.verdict() == Some(false))
        .map(|crossing| {
            let (mut id, rule, cited) = Cited::of(id, crossing.import);
            let (target, symbol) = match crossing.permission {
                Permission::DeniedMember(provider, ty, member) => {
                    id = stable_id(
                        "VIO",
                        &[
                            IdPart::Text(&rule),
                            IdPart::Text(crossing.import.id()),
                            IdPart::Text(provider.label().as_text()),
                            IdPart::Text(ty),
                            IdPart::Text(member),
                        ],
                    );
                    (provider, Some(format!("uses:{ty}.{member}")))
                }
                _ => (crossing.target, crossing.import.symbol().map(str::to_owned)),
            };
            Violation::Unrequired {
                id,
                rule,
                cited,
                source_component: crossing.source.label().as_text().to_owned(),
                target_component: target.label().as_text().to_owned(),
                cause: crate::requires::requires_grants::cause_of(crossing, target),
                symbol,
            }
        })
        .collect();
    let mut access_decisions = crossing_decisions(id, model, &crossings);
    crate::requires::check_grants(
        id,
        model,
        &crossings,
        &mut violations,
        &mut holds,
        &mut access_decisions,
    );
    RequiresOutcome {
        violations: sorted(violations),
        holds,
        written_holds,
        access_decisions,
    }
}

fn crossing_decisions(
    rule_id: &str,
    model: &Model,
    crossings: &[Crossing<'_>],
) -> Vec<AccessDecision> {
    crossings
        .iter()
        .filter_map(|c| {
            let module = c.import.target_module();
            let obs = Some(match c.permission {
                Permission::GrantedMember(_, _, ty, member) => {
                    format!("{module}:uses:{ty}.{member}")
                }
                _ => c
                    .import
                    .symbol()
                    .map_or_else(|| module.to_owned(), |sym| format!("{module}:{sym}")),
            });
            let (verdict, decl, op, reason, uses_constrained) = match c.permission.verdict() {
                Some(false) => return None,
                None => {
                    let msg = if matches!(c.permission, Permission::MissingMember) {
                        crate::requires_written::MISSING_MEMBER
                    } else if matches!(c.permission, Permission::UnprovenRoute) {
                        "a grant matches another type path, but the written route is unproven"
                    } else if c.written_cause.is_some() {
                        "written site does not resolve cross-component port"
                    } else if c.import.written_binding() == Some(false) {
                        "the import has no proven unique binding or origin"
                    } else if c.import.selected_impl() {
                        "published implementation without a granted port"
                    } else {
                        "incomplete import or port evidence"
                    };
                    (
                        AccessVerdict::Undecided,
                        None,
                        None,
                        Some(msg.to_owned()),
                        false,
                    )
                }
                Some(true) => {
                    let (grant_target, granted_op, has_uses) = crossing_grant(model, c)?;
                    (
                        AccessVerdict::Covered,
                        Some(crate::crossing::grant_declaration(c.source, grant_target)),
                        granted_op,
                        None,
                        has_uses,
                    )
                }
            };
            Some(AccessDecision {
                rule: rule_id.to_owned(),
                verdict,
                fact_id: Some(c.import.id().to_owned()),
                evidence: c.import.evidence().to_vec(),
                source_component: c.source.label().as_text().to_owned(),
                target_component: c.target.label().as_text().to_owned(),
                observed_binding: obs,
                contract_declaration: decl,
                granted_operation: op,
                reason,
                uses_constrained,
            })
        })
        .collect()
}

fn crossing_grant<'m>(
    model: &'m Model,
    crossing: &Crossing<'m>,
) -> Option<(&'m archkeel_contract::Component, Option<String>, bool)> {
    let import = crossing.import;
    if let Permission::GrantedMember(provider, port, ..) = crossing.permission {
        return Some((provider, Some(port.to_owned()), true));
    }
    if let Permission::Granted(provider, operation, grant) = crossing.permission {
        return Some((
            provider,
            Some(operation.to_owned()),
            !grant.uses().is_empty(),
        ));
    }
    let named = crate::requires::known_port_name(import);
    if let Some((op, u)) = crate::crossing::find_req_match(
        model,
        crossing.source,
        crossing.target,
        import.binding_operation(),
        PortQuery::Import(import.target_module(), import.symbol(), named),
    ) {
        return Some((crossing.target, op, u));
    }
    if named && import.route_complete() {
        let matched = import
            .reexport_chain()
            .iter()
            .filter_map(|h| h.rsplit_once('.'))
            .filter(|(m, _)| {
                archkeel_model::owner_of(model, m).and_then(|c| model.component_by_id(c))
                    == Some(crossing.target)
            })
            .find_map(|(hm, hn)| {
                crate::crossing::find_req_match(
                    model,
                    crossing.source,
                    crossing.target,
                    import.binding_operation(),
                    PortQuery::Import(hm, Some(hn), true),
                )
            });
        if let Some((op, u)) = matched {
            return Some((crossing.target, op, u));
        }
    }
    if import.selected_impl() && import.route_complete() {
        let pub_hop = import
            .reexport_chain()
            .iter()
            .filter_map(|h| h.rsplit_once('.'))
            .find_map(|(hm, hn)| {
                let comp =
                    archkeel_model::owner_of(model, hm).and_then(|c| model.component_by_id(c))?;
                (comp != crossing.source).then_some((comp, hm, hn))
            });
        if let Some((pub_comp, hm, hn)) = pub_hop {
            return crate::crossing::find_req_match(
                model,
                crossing.source,
                pub_comp,
                import.binding_operation(),
                PortQuery::Import(hm, Some(hn), true),
            )
            .map(|(op, u)| (pub_comp, op, u));
        }
    }
    None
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
            if rule
                .components()
                .as_ref()
                .is_some_and(|labels| !labels.contains(target.label()))
            {
                continue;
            }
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
            found.push(Violation::OuterLayer(Box::new(Layered {
                id: stable_id("VIO-LAYER", &parts),
                rule: id.to_owned(),
                receipt: receipt.clone(),
                evidence: evidence.to_owned(),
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
