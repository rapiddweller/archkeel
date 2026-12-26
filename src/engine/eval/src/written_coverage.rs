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
            | Rule::Limit(_)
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

/// Keep the written crossings used by grants, findings and proof in agreement.
pub(crate) fn assess_crossings<'m>(
    model: &Model,
    rule: &Rule,
    scope: &crate::proof::Scope,
    mut crossings: Vec<crate::crossing::Crossing<'m>>,
) -> (Vec<crate::crossing::Crossing<'m>>, Vec<Reason>) {
    let mut holds = Vec::new();
    let mut has_doors = false;
    for evidence in crate::limits::rule_evidence(model, rule) {
        if door_coverage_holds(model, evidence, &mut holds) {
            has_doors = true;
        }
    }
    if has_doors {
        crossings.retain(|site| !runtime_only(model, scope, site));
        push_crossings_holds(model, rule, crossings.iter().copied(), &mut holds);
    }
    (crossings, holds)
}

// A compiler-bound local callback names no other component. Its runtime choice
// stays in the inventory and cannot satisfy an obligation to use a port.
fn runtime_only(
    model: &Model,
    scope: &crate::proof::Scope,
    site: &crate::crossing::Crossing<'_>,
) -> bool {
    site.from_written_doors
        && site.source == site.target
        && site
            .written_cause
            .is_some_and(|cause| scope.measured_callback(model, cause, site.import))
        && model
            .graph()
            .evidence_of(site.import.source_module())
            .is_some_and(|graph| {
                graph
                    .written_doors()
                    .is_some_and(|doors| doors.complete() && doors.unavailable().is_none())
            })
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
            if let crate::crossing::Permission::MissingMember(reason) = site.permission {
                push_once(holds, Cause::Receipt(reason).into());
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
        Rule::CompleteRequires(_) | Rule::InterfaceBoundary(_) => {
            door_coverage_holds(model, graph, &mut holds);
            let found = if matches!(rule, Rule::CompleteRequires(_)) {
                crate::requires_written::crossings(model, doors)
            } else {
                crate::interface_written::crossings(model, doors)
            };
            push_crossings_holds(
                model,
                rule,
                found
                    .into_iter()
                    .filter(|site| !runtime_only(model, scope, site)),
                &mut holds,
            );
        }
        Rule::Limit(_)
        | Rule::ForbiddenDependency(_)
        | Rule::ForbiddenConstruct(_)
        | Rule::ExternalDependencyScope(_)
        | Rule::CompleteAssignment(_)
        | Rule::RootLayout(_)
        | Rule::CompleteExternalScope(_)
        | Rule::LayerOrder(_)
        | Rule::NoComponentCycles(_)
        | Rule::SiblingIsolation(_)
        | Rule::UnusedPublic(_)
        | Rule::SignatureConformity(_) => {
            let missing = || Cause::Receipt("Missing Rust written site coverage").into();
            match doors.unavailable() {
                _ if decides_as_written(rule, doors) => {}
                Some(Unavailability::Failed { cause }) => {
                    holds.push(Cause::FactsFailed(cause).into())
                }
                _ if !doors.complete() => holds.push(missing()),
                _ => {}
            }
            let unresolved = doors.unresolved().filter(|(cause, import)| {
                // Crossing rules use runtime_only above. Target-sensitive rules still need the target.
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
                if edge_only(rule) && *cause == UnresolvedCause::ClosureCall {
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
                reads_source(model, rule, doors, *cause, import.source_module())
            });
            holds.extend(unresolved_reason(unresolved));
        }
    }
    holds
}

/// Without a compiler build, the graph holds the written imports and `direction.rs` reads the open
/// calls: a direct rule over modules decides from them (AD-4107). A partial build replaces those
/// imports, so it keeps its hold.
fn decides_as_written(rule: &Rule, doors: &archkeel_model::DoorInventory) -> bool {
    doors.unavailable().is_some()
        && match rule {
            Rule::ExternalDependencyScope(_) | Rule::CompleteExternalScope(_) => true,
            Rule::ForbiddenDependency(rule) => !*rule.indirect() && rule.target_symbol().is_none(),
            Rule::Limit(_)
            | Rule::ForbiddenConstruct(_)
            | Rule::CompleteAssignment(_)
            | Rule::RootLayout(_)
            | Rule::CompleteRequires(_)
            | Rule::LayerOrder(_)
            | Rule::InterfaceBoundary(_)
            | Rule::NoComponentCycles(_)
            | Rule::SiblingIsolation(_)
            | Rule::UnusedPublic(_)
            | Rule::SignatureConformity(_) => false,
        }
}

/// Whether the rule reads only written edges, so a closure call hides nothing from it.
fn edge_only(rule: &Rule) -> bool {
    match rule {
        Rule::ExternalDependencyScope(_)
        | Rule::CompleteExternalScope(_)
        | Rule::NoComponentCycles(_)
        | Rule::SiblingIsolation(_) => true,
        Rule::ForbiddenDependency(rule) => rule.target_symbol().is_none(),
        Rule::Limit(_)
        | Rule::ForbiddenConstruct(_)
        | Rule::CompleteAssignment(_)
        | Rule::RootLayout(_)
        | Rule::CompleteRequires(_)
        | Rule::LayerOrder(_)
        | Rule::InterfaceBoundary(_)
        | Rule::UnusedPublic(_)
        | Rule::SignatureConformity(_) => false,
    }
}

/// Whether an unresolved site in the module `source` can change the rule.
fn reads_source(
    model: &Model,
    rule: &Rule,
    doors: &archkeel_model::DoorInventory,
    cause: UnresolvedCause,
    source: &str,
) -> bool {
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
        Rule::ForbiddenDependency(_)
        | Rule::Limit(_)
        | Rule::ForbiddenConstruct(_)
        | Rule::CompleteAssignment(_)
        | Rule::RootLayout(_)
        | Rule::CompleteRequires(_)
        | Rule::LayerOrder(_)
        | Rule::InterfaceBoundary(_)
        | Rule::UnusedPublic(_)
        | Rule::SignatureConformity(_)
        | Rule::NoComponentCycles(_) => true,
    }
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
