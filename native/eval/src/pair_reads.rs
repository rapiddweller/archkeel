// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Decide which unresolved import pairs can change what a rule reads.

use std::collections::HashSet;

use archkeel_contract::{kind_of, Component, CycleLevel, Rule, RuleKind};
use archkeel_model::{claims, in_scope, ComponentId, Held, Model, PairGap, PairOrigin};

use crate::selection::{dependency_sides, Selection};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Reads<'r> {
    NoEdge,
    Modules(&'r str),
    ExternalImports(Option<&'r str>),
    Sides([Selection<'r>; 2]),
    SourceNames([Selection<'r>; 2]),
    Members(Vec<&'r str>),
    Interface,
    Cycles(CycleLevel, Option<Vec<(ComponentId, &'r Component)>>),
    Every,
}

pub(crate) fn reads<'r>(rule: &'r Rule, model: &'r Model) -> Reads<'r> {
    let components = model.contract().components();
    match rule {
        Rule::CompleteAssignment(rule) => Reads::Modules(rule.source().as_text()),
        Rule::ForbiddenDependency(rule) if *rule.indirect() => Reads::Every,
        Rule::ForbiddenDependency(rule) if *rule.source_symbol_only() => {
            Reads::SourceNames(dependency_sides(rule, components))
        }
        Rule::ForbiddenDependency(rule) => Reads::Sides(dependency_sides(rule, components)),
        Rule::SiblingIsolation(rule) => {
            Reads::Members(rule.members().iter().map(|m| m.as_text()).collect())
        }
        Rule::ExternalDependencyScope(rule) => {
            Reads::ExternalImports(Some(rule.dependency().as_text()))
        }
        Rule::NoComponentCycles(rule) => Reads::Cycles(
            *rule.level(),
            rule.components().as_ref().map(|labels| {
                model
                    .components()
                    .iter()
                    .filter(|(_, component)| labels.contains(component.label()))
                    .collect()
            }),
        ),
        other => by_kind(kind_of(other)),
    }
}

fn by_kind(kind: RuleKind) -> Reads<'static> {
    use RuleKind as K;
    match kind {
        K::RootLayout | K::LayerOrder | K::FileSize | K::CompleteAssignment => Reads::NoEdge,
        K::ExternalDependencyScope | K::CompleteExternalScope => Reads::ExternalImports(None),
        K::InterfaceBoundary => Reads::Interface,
        K::ForbiddenDependency
        | K::SiblingIsolation
        | K::NoComponentCycles
        | K::CompleteRequires
        | K::ForbiddenConstruct
        | K::UnusedPublic => Reads::Every,
    }
}

pub(crate) fn reads_dispatch_windows(kind: RuleKind) -> bool {
    kind == RuleKind::ExternalDependencyScope
        || matches!(by_kind(kind), Reads::Interface | Reads::Every)
}

pub(crate) fn intersects_window(model: &Model, gap: &PairGap, reading: &Reads<'_>) -> bool {
    (model.selects(&gap.source) || matches!(reading, Reads::Cycles(..))) && intersects(gap, reading)
}

pub(crate) fn intersects(gap: &PairGap, reads: &Reads<'_>) -> bool {
    let ends = [gap.source.as_str(), gap.target.as_str()];
    let owned = gap.owners.map(|owner| owner.is_some());
    match reads {
        // AD-2260: an unresolved edge cannot change a rule that does not read edges.
        Reads::NoEdge | Reads::Modules(_) => false,
        _ if !gap.observed => true,
        Reads::ExternalImports(dependency) if gap.dispatch => {
            dependency.is_some_and(|name| in_scope(ends[1], name))
        }
        Reads::ExternalImports(_) => gap.target_external,
        Reads::Sides(sides) => sides_match(sides, ends, owned),
        Reads::SourceNames(sides) => {
            (!gap.no_name_route || owned != [true; 2]) && sides_match(sides, ends, owned)
        }
        Reads::Members(members) => members
            .iter()
            .any(|member| ends.iter().any(|end| in_scope(end, member))),
        Reads::Interface => !gap.execution || owned != [true; 2],
        Reads::Cycles(CycleLevel::Module, scope) => gap
            .module_cycle
            .as_ref()
            .is_some_and(|members| module_cycle_selected(members, scope.as_deref())),
        Reads::Cycles(CycleLevel::Component, scope) => {
            owned != [true; 2]
                || gap.component_cycle.as_ref().is_some_and(|members| {
                    scope
                        .as_ref()
                        .is_none_or(|selected| selected.iter().any(|(id, _)| members.contains(id)))
                })
        }
        Reads::Every => true,
    }
}

/// An unresolved source module can hide a nonblank file with no unique owner.
/// A module cycle is read when no scope is selected or a selected component claims a member.
fn module_cycle_selected(members: &[String], scope: Option<&[(ComponentId, &Component)]>) -> bool {
    scope.is_none_or(|selected| {
        selected
            .iter()
            .any(|(_, component)| members.iter().any(|member| claims(component, member)))
    })
}

pub(crate) fn missing_assignment(model: &Model, gap: &PairGap, scope: &str) -> bool {
    !gap.execution
        && !gap.observed
        && [&gap.source, &gap.target]
            .into_iter()
            .zip(gap.owners)
            .any(|(name, owner)| {
                owner.is_none()
                    && model.source_scope_contains(name)
                    && in_scope(name, scope)
                    && !model
                        .graph()
                        .module_rows()
                        .any(|(_, module)| module.name() == name)
            })
}

pub(crate) fn sides_match(sides: &[Selection<'_>; 2], ends: [&str; 2], owned: [bool; 2]) -> bool {
    (sides[0].matches(ends[0]) || !owned[0]) && (sides[1].matches(ends[1]) || !owned[1])
}

pub(crate) fn hold<'a>(
    reading: &Reads<'_>,
    gaps: impl Iterator<Item = &'a PairGap>,
    named: impl Iterator<Item = (&'a str, &'a str)>,
) -> Option<Held> {
    let interface = matches!(reading, Reads::Interface);
    let gaps = gaps.map(|gap| {
        (
            gap.source.as_str(),
            gap.target.as_str(),
            Some(gap.id.as_str()),
            interface.then(|| gap.origin()),
        )
    });
    let named = named.map(|(source, target)| {
        (
            source,
            target,
            None,
            interface.then_some(PairOrigin::NamedSite),
        )
    });
    let mut seen = HashSet::new();
    let source_names = matches!(reading, Reads::SourceNames(_));
    Held::collect(
        gaps.chain(named)
            .filter(|(source, target, _, _)| !source_names || seen.insert((*source, *target))),
    )
}

#[cfg(test)]
#[path = "pair_reads_tests.rs"]
mod tests;
