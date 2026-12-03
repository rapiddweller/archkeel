// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Decide which missing written sites a rule reads, even with an incomplete inventory.

use archkeel_contract::Rule;
use archkeel_facts::door::{Unavailability, UnresolvedCause};
use archkeel_model::{
    crossings, dependency_sides, in_scope, interface_crossings, Cause, HeldImport, InterfaceGap,
    Model, Producer, Reason,
};

pub(crate) fn holds(model: &Model, rule: &Rule) -> Vec<Reason> {
    let graph = model.graph();
    let missing = || Cause::Receipt("Missing Rust written site coverage").into();
    if matches!(
        rule,
        Rule::CompleteAssignment(_)
            | Rule::RootLayout(_)
            | Rule::FileSize(_)
            | Rule::ForbiddenConstruct(_)
    ) {
        return Vec::new();
    }
    let Some(doors) = graph.written_doors() else {
        return (graph.observed().analysis().written_sites_required
            && graph.settings().producer() == Producer::Trusted)
            .then(missing)
            .into_iter()
            .collect();
    };
    let mut holds = Vec::new();
    match doors.unavailable() {
        Some(Unavailability::Failed { cause }) => holds.push(Cause::FactsFailed(cause).into()),
        _ if !doors.complete() => holds.push(missing()),
        _ => {}
    }
    let found = match rule {
        Rule::CompleteRequires(rule) => crossings(model, rule),
        Rule::InterfaceBoundary(rule) => interface_crossings(model, rule),
        _ => {
            holds.extend(
                archkeel_model::unresolved_written_sites(doors, |source| {
                    model.selects(source)
                        && match rule {
                            Rule::ForbiddenDependency(rule) if !*rule.indirect() => {
                                dependency_sides(rule, model.contract().components())[0]
                                    .matches(source)
                            }
                            Rule::SiblingIsolation(rule) => rule
                                .members()
                                .iter()
                                .any(|member| in_scope(source, member.as_text())),
                            Rule::CompleteExternalScope(rule) => {
                                in_scope(source, rule.source().as_text())
                            }
                            _ => true,
                        }
                })
                .err(),
            );
            return holds;
        }
    };
    if doors.missing_owner(model) {
        holds.push(
            Cause::Receipt("A written Rust site names a module that no component owns").into(),
        );
    }
    let unresolved: Vec<_> = found
        .into_iter()
        .filter(|site| site.permission.is_none())
        .map(|site| HeldImport {
            gap: InterfaceGap::UnreadBinding,
            source: site.import.source_module().to_owned(),
            target: site.import.target_module().to_owned(),
            name: site.import.symbol().map(str::to_owned),
            cause: None,
            written_cause: site.written_cause,
            site_id: (site.written_cause == Some(UnresolvedCause::UnlocatedSpan))
                .then(|| site.import.id().to_owned()),
            evidence: site.import.evidence().to_vec(),
        })
        .collect();
    if !unresolved.is_empty() {
        holds.push(Cause::WrittenSites(unresolved).into());
    }
    if matches!(rule, Rule::InterfaceBoundary(_))
        && !model.graph().module_rows().any(|(id, _)| model.holds(id))
    {
        holds.push(Reason::NoSubjects);
    }
    holds
}
