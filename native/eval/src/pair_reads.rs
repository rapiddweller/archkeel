// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Decide which unresolved import pairs can change what a rule reads.

use std::collections::HashSet;

use archkeel_contract::{kind_of, Component, Rule, RuleKind};
use archkeel_model::{dependency_sides, in_scope, Held, PairGap, PairOrigin, Selection};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Reads<'r> {
    NoEdge,
    Modules,
    ExternalImports(Option<&'r str>),
    Sides([Selection<'r>; 2]),
    SourceNames([Selection<'r>; 2]),
    Members(Vec<&'r str>),
    Interface,
    Cycles(usize),
    Every,
}

pub(crate) fn reads<'r>(rule: &'r Rule, components: &'r [Component], rules: &[Rule]) -> Reads<'r> {
    match rule {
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
        Rule::NoComponentCycles(_) => rules
            .iter()
            .position(|candidate| candidate == rule)
            .map_or(Reads::Every, Reads::Cycles),
        other => by_kind(kind_of(other)),
    }
}

fn by_kind(kind: RuleKind) -> Reads<'static> {
    use RuleKind as K;
    match kind {
        K::RootLayout | K::LayerOrder | K::FileSize => Reads::NoEdge,
        K::CompleteAssignment => Reads::Modules,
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

pub(crate) fn intersects(gap: &PairGap, reads: &Reads<'_>) -> bool {
    if !gap.observed {
        return true;
    }
    let ends = [gap.source.as_str(), gap.target.as_str()];
    match reads {
        Reads::NoEdge | Reads::Modules => false,
        Reads::ExternalImports(dependency) if gap.dispatch => {
            dependency.is_some_and(|name| in_scope(ends[1], name))
        }
        Reads::ExternalImports(_) => gap.target_external,
        Reads::Sides(sides) => sides_match(sides, ends, gap.owned),
        Reads::SourceNames(sides) => {
            (!gap.no_name_route || gap.owned != [true; 2]) && sides_match(sides, ends, gap.owned)
        }
        Reads::Members(members) => members
            .iter()
            .any(|member| ends.iter().any(|end| in_scope(end, member))),
        Reads::Interface => !gap.execution || gap.owned != [true; 2],
        Reads::Cycles(rule) => gap.cycle_rules.contains(rule),
        Reads::Every => true,
    }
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
