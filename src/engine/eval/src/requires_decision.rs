// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The decision of `complete_requires` (slice S5, AD-380): does a grant of the contract cover an
//! access between two components? It gives the violations, the open accesses and one decision
//! for each access.
//!
//! Reference engine: `check/evaluation/rules.py:1877` `requires_violations`.

use std::collections::HashSet;

use archkeel_contract::CompleteRequires;
use archkeel_facts::identity::{stable_id, Part as IdPart};
use archkeel_model::{Cause, Model, Reason};

use crate::cited::Cited;
use crate::crossing::{Crossing, Permission, PortQuery};
use crate::decide::{AccessDecision, AccessVerdict};
use crate::violation::{sorted, Violation};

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
    let mut unproven = HashSet::new();
    let mut causes = std::collections::BTreeSet::new();
    for crossing in crossings
        .iter()
        .filter(|crossing| crossing.permission.verdict().is_none())
    {
        if crossing.from_written_doors {
            unproven.insert(crossing.import.id());
        } else if crossing.import.selected_impl() {
            publication = true;
        } else if let Some(cause) =
            crate::requires::requires_aliases::alias_cause(model, crossing.import)
        {
            causes.insert(cause);
        } else {
            undecided += 1;
        }
    }
    let mut holds: Vec<Reason> = publication
        .then(|| Cause::published_impl().into())
        .into_iter()
        .chain((undecided != 0).then(|| Cause::Undecided(undecided).into()))
        .chain(causes.into_iter().map(|cause| Cause::Receipt(cause).into()))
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
    let mut access_decisions = crossing_decisions(id, model, &crossings, &unproven);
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
    unproven: &HashSet<&str>,
) -> Vec<AccessDecision> {
    crossings
        .iter()
        .filter_map(|c| {
            let module = c.import.target_module();
            // Only report a member if no build holds the same written site.
            let held = unproven.contains(c.import.id());
            let obs = Some(match (c.permission, c.import.symbol()) {
                (Permission::GrantedMember(_, _, ty, member), _) if !held => {
                    format!("{module}:uses:{ty}.{member}")
                }
                (_, Some(sym)) => format!("{module}:{sym}"),
                _ => module.to_owned(),
            });
            let (verdict, decl, op, reason, uses_constrained) = match c.permission.verdict() {
                Some(false) => return None,
                None => {
                    let msg = crate::requires_written::undecided_reason(model, c);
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
