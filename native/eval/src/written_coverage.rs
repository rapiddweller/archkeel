// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Decide which missing written sites a rule reads, even with an incomplete inventory.

use crate::selection::dependency_sides;
use archkeel_contract::Rule;
use archkeel_facts::door::{Unavailability, UnresolvedCause};
use archkeel_model::{in_scope, Cause, Graph, Import, InterfaceGap, Model, Producer, Reason};

/// The compiler import receipt used by an import comparison: the first profile that lacks its inventory names it.
pub(crate) fn import_gap(graph: &Graph) -> Option<String> {
    graph.evidence_all().into_iter().find_map(profile_gap)
}

fn profile_gap(graph: &Graph) -> Option<String> {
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
pub(crate) fn holds(model: &Model, rule: &Rule) -> Vec<Reason> {
    let mut holds: Vec<Reason> = Vec::new();
    for evidence in crate::limits::rule_evidence(model, rule) {
        for hold in profile_holds(model, rule, evidence) {
            if !holds.contains(&hold) {
                holds.push(hold);
            }
        }
    }
    holds
}

fn profile_holds(model: &Model, rule: &Rule, graph: &Graph) -> Vec<Reason> {
    let missing = || Cause::Receipt("Missing Rust written site coverage").into();
    if matches!(
        rule,
        Rule::FileSize(_)
            | Rule::ForbiddenConstruct(_)
            | Rule::LayerOrder(_)
            | Rule::SignatureConformity(_)
    ) {
        return Vec::new();
    }
    let layout_scope = match rule {
        Rule::CompleteAssignment(rule) => Some(rule.source().as_text()),
        Rule::RootLayout(rule) => Some(rule.root().as_text()),
        _ => None,
    };
    let Some(doors) = graph.written_doors() else {
        if layout_scope.is_some() {
            return Vec::new();
        }
        return (graph.observed().analysis().written_sites_required
            && graph.settings().producer() == Producer::Trusted)
            .then(missing)
            .into_iter()
            .collect();
    };
    if let Some(scope) = layout_scope {
        // Layout rules do not require compiler facts when not configured (`allow_build=false`);
        // when compiler facts are present and complete (AD-2406), unbuilt non-platform cfg items
        // and orphan files outside the module tree still hold.
        if doors.unavailable().is_some() || !doors.complete() {
            return Vec::new();
        }
        let unresolved = doors.unresolved().filter(|(cause, import)| {
            matches!(
                cause,
                UnresolvedCause::OutsideConfiguration | UnresolvedCause::OutsideModuleTree
            ) && in_scope(import.source_module(), scope)
        });
        return unresolved_reason(unresolved).into_iter().collect();
    }
    let mut holds = Vec::new();
    match doors.unavailable() {
        Some(Unavailability::Failed { cause }) => holds.push(Cause::FactsFailed(cause).into()),
        _ if !doors.complete() => holds.push(missing()),
        _ => {}
    }
    let found = match rule {
        Rule::CompleteRequires(rule) => crate::requires::crossings(model, rule),
        Rule::InterfaceBoundary(rule) => crate::provider_door::interface_crossings(model, rule),
        _ => {
            let unresolved = doors.unresolved().filter(|(cause, import)| {
                let source = import.source_module();
                match rule {
                    Rule::ForbiddenDependency(rule) if !*rule.indirect() => {
                        // AD-924: `source_symbol_only` checks written source names, not runtime
                        // callback or generic execution dispatch.
                        let execution_only = *rule.source_symbol_only()
                            && matches!(
                                cause,
                                UnresolvedCause::GenericOrVirtual | UnresolvedCause::ClosureCall
                            );
                        !execution_only && dependency_sides(rule)[0].matches(source)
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
            return holds;
        }
    };
    if doors.missing_owner(model) {
        holds.push(
            Cause::Receipt("A written Rust site names a module that no component owns").into(),
        );
    }
    let unresolved = found
        .into_iter()
        .filter(|site| site.from_written_doors && site.permission.is_none())
        .map(|site| (site.import, site.written_cause));
    holds.extend(binding_reason(unresolved));
    if matches!(rule, Rule::InterfaceBoundary(_)) && model.graph().module_rows().next().is_none() {
        holds.push(Reason::NoSubjects);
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
