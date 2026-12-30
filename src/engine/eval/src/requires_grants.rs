// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Consumer-side enforcement of `Grant.obligation` (`required`) under `complete_requires`.

use std::collections::{HashMap, HashSet};

use archkeel_contract::Component;
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::profile_traits::Layout;
use archkeel_facts::reason::GapKind;
use archkeel_model::{Cause, ComponentId, Graph, Model, Reason};

#[path = "requires_uses.rs"]
mod requires_uses;

use crate::cited::Cited;
use crate::crossing::{has_grant, Crossing, Permission};
use crate::decide::{AccessDecision, AccessVerdict};
use crate::requires_cause::RequiresCause;
use crate::violation::Violation;

/// The cause of one crossing that no `requires` entry covers, with its provider `target`.
pub(crate) fn cause_of(crossing: &Crossing<'_>, target: &Component) -> RequiresCause {
    match crossing.permission {
        Permission::DeniedMember(_, type_name, member) => RequiresCause::DeniedMember {
            type_name: (*type_name).to_owned(),
            member: (*member).to_owned(),
        },
        _ if has_grant(crossing.source, target) => RequiresCause::MissingPort,
        _ => RequiresCause::Undeclared,
    }
}

pub(super) fn check(
    rule_id: &str,
    model: &Model,
    crossings: &[Crossing<'_>],
    violations: &mut Vec<Violation>,
    holds: &mut Vec<Reason>,
    decisions: &mut Vec<AccessDecision>,
) {
    check_obligations(rule_id, model, crossings, violations, holds);
    let mut audit = requires_uses::check(rule_id, model, violations, holds);
    for crossing in crossings {
        if let Permission::MissingMember(reason) = crossing.permission {
            audit.hold_sites(crossing.import.evidence(), reason);
        }
    }
    decisions.append(&mut audit.decisions);
    for d in decisions.iter_mut() {
        if d.verdict == AccessVerdict::Covered && d.uses_constrained {
            if let Some(reason) = audit.hold_for(d) {
                d.verdict = AccessVerdict::Undecided;
                d.contract_declaration = None;
                d.granted_operation = None;
                d.reason = Some(reason.to_owned());
            }
        }
    }
    let verdict_rank = |v: AccessVerdict| match v {
        AccessVerdict::Covered => 0u8,
        AccessVerdict::Undecided => 1u8,
    };
    decisions.sort_by(|a, b| {
        (
            a.rule.as_str(),
            verdict_rank(a.verdict),
            a.source_component.as_str(),
            a.target_component.as_str(),
            a.fact_id.as_deref().unwrap_or(""),
            &a.evidence,
            a.observed_binding.as_deref().unwrap_or(""),
            a.contract_declaration.as_deref().unwrap_or(""),
            a.granted_operation.as_deref().unwrap_or(""),
            a.reason.as_deref().unwrap_or(""),
        )
            .cmp(&(
                b.rule.as_str(),
                verdict_rank(b.verdict),
                b.source_component.as_str(),
                b.target_component.as_str(),
                b.fact_id.as_deref().unwrap_or(""),
                &b.evidence,
                b.observed_binding.as_deref().unwrap_or(""),
                b.contract_declaration.as_deref().unwrap_or(""),
                b.granted_operation.as_deref().unwrap_or(""),
                b.reason.as_deref().unwrap_or(""),
            ))
    });
    decisions.dedup();
}

fn check_obligations(
    rule_id: &str,
    model: &Model,
    crossings: &[Crossing<'_>],
    violations: &mut Vec<Violation>,
    holds: &mut Vec<Reason>,
) {
    let owners = model.module_owners();
    let mut owned_by_comp: HashMap<ComponentId, Vec<&str>> = HashMap::new();
    for (&module, &cid) in &owners {
        owned_by_comp.entry(cid).or_default().push(module);
    }

    for (source_id, source) in model.component_entries() {
        if source.lifecycle().is_some() {
            continue;
        }
        let Some(reqs) = source.requires() else {
            continue;
        };
        let mut complete = None;
        for req in reqs {
            if !req.required() {
                continue;
            }
            let Some(target) = model
                .component(req.component().as_text())
                .and_then(|id| model.component_by_id(id))
            else {
                continue;
            };
            if target.lifecycle().is_some() {
                continue;
            }
            let unread = match observed_usage(model, crossings, source, target) {
                Usage::Observed => continue,
                Usage::Unread(why) => Some(why),
                Usage::Absent => None,
            };
            let covered = complete.get_or_insert_with(|| {
                let modules = owned_by_comp.get(&source_id).map_or(&[][..], Vec::as_slice);
                consumer_coverage_complete(model, source_id, modules)
            });
            if let Some(why) = unread {
                holds.push(Cause::InputHold(GapKind::Other, why).into());
            } else if *covered {
                violations.push(obligation_violation(rule_id, source, target));
            } else {
                holds.push(
                    Cause::InputHold(
                        GapKind::Other,
                        format!(
                            "consumer coverage is incomplete for required grant {} -> {}",
                            source.id().as_text(),
                            target.id().as_text()
                        ),
                    )
                    .into(),
                );
            }
        }
    }
}

fn obligation_violation(rule_id: &str, source: &Component, target: &Component) -> Violation {
    // The declaration is the subject. No particular module proves an absent access.
    Violation::Unrequired {
        id: stable_id(
            "VIO",
            &[
                Part::Text(rule_id),
                Part::Text(source.label().as_text()),
                Part::Text(target.label().as_text()),
                Part::Text("obligation"),
            ],
        ),
        rule: rule_id.to_owned(),
        cited: Cited {
            possible: true,
            import: None,
            source_module: source.label().as_text().to_owned(),
            target_module: target.label().as_text().to_owned(),
            source_component: Some(source.label().as_text().to_owned()),
            target_component: Some(target.label().as_text().to_owned()),
            evidence: Vec::new(),
        },
        source_component: source.label().as_text().to_owned(),
        target_component: target.label().as_text().to_owned(),
        cause: RequiresCause::UnusedRequiredGrant,
        symbol: None,
    }
}

/// What the evidence says about a use of a required grant.
enum Usage {
    Observed,
    Absent,
    /// No use is seen, but a re-export can hide one and nobody checked the reads.
    Unread(String),
}

fn observed_usage(
    model: &Model,
    crossings: &[Crossing<'_>],
    source: &Component,
    target: &Component,
) -> Usage {
    if crossings
        .iter()
        .any(|c| c.source.id() == source.id() && c.target.id() == target.id())
        || model
            .observed_crossings()
            .any(|o| o.source.id() == source.id() && o.target.id() == target.id())
    {
        return Usage::Observed;
    }
    let mut unread = None;
    for graph in model.graph().evidence_all() {
        let symbols = match model.profile_symbols(graph) {
            Ok(symbols) => symbols,
            Err(missing) => {
                if crate::profiles::component_in_evidence(model, source, graph) {
                    unread = unread.or(requires_uses::evidence::unread_restriction(graph, missing));
                }
                continue;
            }
        };
        let owned = |id: &str, comp: &Component| {
            requires_uses::audit::entity_owner(model, symbols, id)
                .is_some_and(|c| c.id() == comp.id())
        };
        let used = symbols.edges().iter().any(|edge| {
            if !owned(&edge.source, source) {
                return false;
            }
            match edge.target.as_deref() {
                Some(tid) => owned(tid, target),
                None => {
                    edge.exhaustive
                        && !edge.candidates.is_empty()
                        && edge.candidates.iter().all(|tid| owned(tid, target))
                }
            }
        });
        if used {
            return Usage::Observed;
        }
    }
    unread.map_or(Usage::Absent, Usage::Unread)
}

fn consumer_coverage_complete(model: &Model, source_id: ComponentId, source_mods: &[&str]) -> bool {
    if source_mods.is_empty()
        || model
            .pairs()
            .iter()
            .any(|pg| pg.owners()[0] == Some(source_id))
    {
        return false;
    }
    let mod_set: HashSet<&str> = source_mods.iter().copied().collect();
    let graph = model.graph();
    if !graph.is_mixed() {
        return profile_complete_for(model, graph, &mod_set);
    }
    let profiles: HashSet<_> = source_mods.iter().map(|m| graph.profile_of(m)).collect();
    profiles.into_iter().all(|profile| {
        profile
            .and_then(|name| graph.profile_graph(name))
            .is_some_and(|g| profile_complete_for(model, g, &mod_set))
    })
}

fn profile_complete_for(model: &Model, graph: &Graph, mod_set: &HashSet<&str>) -> bool {
    // Without a closure of the imports, an absent use proves nothing.
    if graph.observed().analysis().layout == Layout::DirectImports
        || !graph.observed().inventory_complete()
        || !graph.incomplete().is_empty()
    {
        return false;
    }
    let has_gap = graph.coverage_gaps().iter().any(|gap| {
        gap.whole
            || gap.module.as_deref().is_some_and(|m| mod_set.contains(m))
            || gap.source.as_deref().is_some_and(|m| mod_set.contains(m))
    });
    if has_gap {
        return false;
    }
    let unresolved = graph
        .unresolved_imports()
        .iter()
        .any(|u| mod_set.contains(u.source.as_str()))
        || graph
            .macro_bodies()
            .iter()
            .any(|(m, _)| mod_set.contains(m.as_str()));
    if unresolved {
        return false;
    }
    if !graph.observed().analysis().written_sites_required {
        return true;
    }
    let Some(doors) = graph.written_doors() else {
        return false;
    };
    doors.complete()
        && doors.unavailable().is_none()
        && !doors.missing_owner(model)
        && !doors
            .unresolved()
            .any(|(_, imp)| mod_set.contains(imp.source_module()))
}
