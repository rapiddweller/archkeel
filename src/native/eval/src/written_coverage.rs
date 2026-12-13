// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Decide which missing written sites a rule reads, even with an incomplete inventory.

use crate::selection::dependency_sides;
use archkeel_contract::Rule;
use archkeel_facts::door::{Unavailability, UnresolvedCause};
use archkeel_model::{
    in_scope, owner_of, Cause, Graph, Import, InterfaceGap, Model, Producer, Reason,
};

/// The compiler import receipt used by an import comparison: the first profile that lacks its inventory names it.
pub(crate) fn import_gap(graph: &Graph) -> Option<String> {
    graph.evidence_all().into_iter().find_map(profile_gap)
}

pub(super) fn profile_gap(graph: &Graph) -> Option<String> {
    if !graph.observed().analysis().written_sites_required {
        return None;
    }
    let missing = || "missing Rust written site coverage".to_owned();
    let Some(doors) = graph.written_doors() else {
        return Some(missing());
    };
    if let Some(Unavailability::Failed { cause }) = doors.unavailable() {
        return Some(Cause::FactsFailed(cause).to_string());
    }
    (!doors.complete()).then(missing)
}

/// The holds of a rule over the written-site evidence of each profile that it reads: a profile that requires the
/// compiler's inventory holds the rule when its own inventory is missing or incomplete.
pub(crate) fn holds(model: &Model, rule: &Rule, scope: &crate::proof::Scope) -> Vec<Reason> {
    if matches!(
        rule,
        Rule::CompleteAssignment(_)
            | Rule::RootLayout(_)
            | Rule::FileSize(_)
            | Rule::ForbiddenConstruct(_)
            | Rule::LayerOrder(_)
            | Rule::SignatureConformity(_)
    ) {
        return Vec::new();
    }
    let mut holds: Vec<Reason> = Vec::new();
    for evidence in crate::limits::rule_evidence(model, rule) {
        for hold in profile_holds(model, rule, evidence, scope) {
            push_once(&mut holds, hold);
        }
    }
    holds
}

/// Written-door holds derived from already-computed crossings for `CompleteRequires` or `InterfaceBoundary`.
pub(crate) fn holds_with_crossings(
    model: &Model,
    rule: &Rule,
    crossings: &[crate::crossing::Crossing<'_>],
) -> Vec<Reason> {
    let mut holds = Vec::new();
    let mut has_doors = false;
    for evidence in crate::limits::rule_evidence(model, rule) {
        if door_coverage_holds(model, evidence, &mut holds) {
            has_doors = true;
        }
    }
    if has_doors {
        push_crossings_holds(model, rule, crossings.iter().copied(), &mut holds);
    }
    holds
}

fn push_once(holds: &mut Vec<Reason>, hold: Reason) {
    if !holds.contains(&hold) {
        holds.push(hold);
    }
}

fn door_coverage_holds(model: &Model, graph: &Graph, holds: &mut Vec<Reason>) -> bool {
    let missing = || Cause::Receipt("Missing Rust written site coverage").into();
    let Some(doors) = graph.written_doors() else {
        if graph.observed().analysis().written_sites_required
            && graph.settings().producer() == Producer::Trusted
        {
            push_once(holds, missing());
        }
        return false;
    };
    match doors.unavailable() {
        Some(Unavailability::Failed { cause }) => {
            push_once(holds, Cause::FactsFailed(cause).into())
        }
        _ if !doors.complete() => push_once(holds, missing()),
        _ => {}
    }
    if doors.missing_owner(model) {
        push_once(
            holds,
            Cause::Receipt("A written Rust site names a module that no component owns").into(),
        );
    }
    true
}

fn push_crossings_holds<'m>(
    model: &Model,
    rule: &Rule,
    crossings: impl Iterator<Item = crate::crossing::Crossing<'m>>,
    holds: &mut Vec<Reason>,
) {
    let unresolved = crossings
        .filter(|site| {
            if matches!(site.permission, crate::crossing::Permission::MissingMember) {
                push_once(
                    holds,
                    Cause::Receipt(crate::requires_written::MISSING_MEMBER).into(),
                );
                return false;
            }
            site.from_written_doors && site.permission.verdict().is_none()
        })
        .map(|site| (site.import, site.written_cause));
    if let Some(reason) = binding_reason(unresolved) {
        push_once(holds, reason);
    }
    if matches!(rule, Rule::InterfaceBoundary(_)) && model.graph().module_rows().next().is_none() {
        push_once(holds, Reason::NoSubjects);
    }
}

fn profile_holds(
    model: &Model,
    rule: &Rule,
    graph: &Graph,
    scope: &crate::proof::Scope,
) -> Vec<Reason> {
    let mut holds = Vec::new();
    let Some(doors) = graph.written_doors() else {
        door_coverage_holds(model, graph, &mut holds);
        return holds;
    };
    match rule {
        Rule::CompleteRequires(_) => {
            door_coverage_holds(model, graph, &mut holds);
            let found = crate::requires_written::crossings(model, doors);
            push_crossings_holds(model, rule, found.into_iter(), &mut holds);
        }
        Rule::InterfaceBoundary(_) => {
            door_coverage_holds(model, graph, &mut holds);
            let found = crate::interface_written::crossings(model, doors);
            push_crossings_holds(model, rule, found.into_iter(), &mut holds);
        }
        _ => {
            let missing = || Cause::Receipt("Missing Rust written site coverage").into();
            match doors.unavailable() {
                Some(Unavailability::Failed { cause }) => {
                    holds.push(Cause::FactsFailed(cause).into())
                }
                _ if !doors.complete() => holds.push(missing()),
                _ => {}
            }
            let edge_only_rule = match rule {
                Rule::ExternalDependencyScope(_)
                | Rule::CompleteExternalScope(_)
                | Rule::NoComponentCycles(_)
                | Rule::SiblingIsolation(_) => true,
                Rule::ForbiddenDependency(rule) => rule.target_symbol().is_none(),
                _ => false,
            };
            let unresolved = doors.unresolved().filter(|(cause, import)| {
                // Only written cycles and written public-name uses can rely on the
                // separately checked invocation. Target-sensitive rules still need its target.
                if matches!(rule, Rule::NoComponentCycles(_) | Rule::UnusedPublic(_))
                    && doors.complete()
                    && doors.unavailable().is_none()
                    && scope.measured_callback(model, *cause, import)
                {
                    return false;
                }
                // Field calls retain the original generic cause for all other rules.
                let cause = match cause {
                    UnresolvedCause::WindowedField => &UnresolvedCause::GenericOrVirtual,
                    other => other,
                };
                // A generic callback can reach another module even when its trait door is bound.
                if edge_only_rule && *cause == UnresolvedCause::ClosureCall {
                    return false;
                }
                // External rules read the written crate, not the callback's chosen target (AD-2550).
                if matches!(
                    cause,
                    UnresolvedCause::GenericOrVirtual
                        | UnresolvedCause::BoundCallback
                        | UnresolvedCause::WindowedCallback
                ) && matches!(
                    rule,
                    Rule::ExternalDependencyScope(_) | Rule::CompleteExternalScope(_)
                ) {
                    return false;
                }
                let source = import.source_module();
                match rule {
                    Rule::ForbiddenDependency(rule) if !*rule.indirect() => {
                        let bound_name = *rule.source_symbol_only()
                            && matches!(
                                cause,
                                UnresolvedCause::BoundCallback | UnresolvedCause::WindowedCallback
                            )
                            && doors.complete()
                            && doors.unavailable().is_none()
                            && owner_of(model, source).is_some();
                        !bound_name && dependency_sides(rule)[0].matches(source)
                    }
                    Rule::SiblingIsolation(rule) => rule
                        .members()
                        .iter()
                        .any(|member| in_scope(source, member.as_text())),
                    Rule::CompleteExternalScope(rule) => in_scope(source, rule.source().as_text()),
                    Rule::ExternalDependencyScope(rule) => {
                        !(rule
                            .exact_sources()
                            .iter()
                            .any(|exact| exact.as_text() == source)
                            || rule
                                .allowed_sources()
                                .iter()
                                .any(|allowed| in_scope(source, allowed.as_text())))
                    }
                    _ => true,
                }
            });
            holds.extend(unresolved_reason(unresolved));
        }
    }
    holds
}

/// Read a binding hold from unresolved written sites selected by the caller.
pub(crate) fn unresolved_reason<'m>(
    unresolved: impl Iterator<Item = (UnresolvedCause, &'m Import)>,
) -> Option<Reason> {
    binding_reason(unresolved.map(|(cause, import)| (import, Some(cause))))
}

fn binding_reason<'m>(
    unresolved: impl Iterator<Item = (&'m Import, Option<UnresolvedCause>)>,
) -> Option<Reason> {
    let sites: Vec<_> = unresolved
        .map(|(import, cause)| {
            let mut held = import.held_binding(InterfaceGap::UnreadBinding, import.symbol());
            held.written_cause = cause;
            held.site_id =
                (cause == Some(UnresolvedCause::UnlocatedSpan)).then(|| import.id().to_owned());
            held
        })
        .collect();
    (!sites.is_empty()).then(|| Cause::WrittenSites(sites).into())
}
