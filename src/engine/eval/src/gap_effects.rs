// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The rules that a gap with an effect holds (AD-564).
//!
//! This file states for each rule kind which facts of a module the rule reads (`reads`). A gap
//! with an effect (`gap_class.rs`) holds a rule only when the effect meets the read set of the
//! rule.
//!
//! The match of `reads` has no catch-all arm: a new rule kind does not compile until it states
//! what it reads.

use std::collections::BTreeSet;

use archkeel_contract::{kind_of, ConstructKind, CycleLevel, Rule, RuleKind};
use archkeel_facts::data::GapEffect;

use crate::selection::dependency_sides;
use archkeel_model::{claims, in_scope, owner_of, Applied, Cause, Doubt, Model, Reason, Scoped};

pub(crate) fn page_load_hold(model: &Model) -> Option<Reason> {
    Scoped::of(
        model
            .page_load_gaps()
            .iter()
            .map(|gap| gap.id.clone())
            .collect(),
        vec![Doubt::WindowInventory],
    )
    .map(|scoped| Cause::ScopedGaps(scoped).into())
}

/// The facts of one module that a rule reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ReadSet {
    /// The import edges that leave the module.
    edges: bool,
    /// The rule checks the written import inventory, including local and builtin targets.
    written_imports_only: bool,
    /// The code of the module: its members, its positions and its constructs.
    code: bool,
    /// The file of the module and its place in the layout (`L`).
    layout: bool,
}

impl ReadSet {
    const BOTH: ReadSet = ReadSet {
        edges: true,
        written_imports_only: false,
        code: true,
        layout: false,
    };
    /// Each fact of each module: the run reads all of them.
    const ALL: ReadSet = ReadSet {
        edges: true,
        written_imports_only: false,
        code: true,
        layout: true,
    };

    fn of_kind(kind: RuleKind) -> Self {
        // Qualify RuleKind variants directly so rustc-facts preserves the crate-root facade.
        match kind {
            RuleKind::RootLayout | RuleKind::CompleteAssignment => Self {
                layout: true,
                ..Self::default()
            },
            RuleKind::LayerOrder | RuleKind::Limit | RuleKind::SignatureConformity => {
                Self::default()
            }
            RuleKind::ExternalDependencyScope | RuleKind::CompleteExternalScope => Self {
                edges: true,
                written_imports_only: true,
                ..Self::default()
            },
            RuleKind::SiblingIsolation | RuleKind::NoComponentCycles => Self {
                edges: true,
                ..Self::default()
            },
            RuleKind::ForbiddenDependency
            | RuleKind::CompleteRequires
            | RuleKind::InterfaceBoundary
            | RuleKind::ForbiddenConstruct
            | RuleKind::UnusedPublic => Self::BOTH,
        }
    }

    fn in_scope(self, selected: bool) -> Self {
        if selected {
            self
        } else {
            Self::default()
        }
    }

    fn any(self) -> bool {
        self.edges || self.code
    }
}

/// The kinds of runtime windows that a linked scan can list.
#[derive(Clone, Copy, ::serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowKind {
    /// An unresolved runtime dispatch between two modules.
    PairDispatch,
    /// A dynamic import with an unresolved target.
    DynamicImport,
    /// An effect on the outgoing edges of a module.
    Edges,
    /// An effect on the code and edges of selected modules.
    Modules,
    /// An effect on the symbols of a module.
    Symbols,
    /// An effect that can change any module.
    EveryModule,
    /// The runtime loader windows of the fixed-load check.
    RuntimeLoad,
    /// All runtime windows in the frame, including windows with approval.
    All,
}

pub(crate) fn effect_window_kinds(kind: RuleKind) -> impl Iterator<Item = WindowKind> {
    let reads = ReadSet::of_kind(kind);
    [
        reads.edges.then_some(WindowKind::Edges),
        reads.code.then_some(WindowKind::Symbols),
        reads.any().then_some(WindowKind::Modules),
        reads.any().then_some(WindowKind::EveryModule),
    ]
    .into_iter()
    .flatten()
}

/// True when a non-window gap effect in `graph` holding `rule` can hide a static user (`Edges`,
/// `Modules`, or `EveryModule`). `Symbols`, `Layout`, and runtime-only `GlobalRead` leave written
/// static import users observable and do not erase established `FAIL` findings (#3222).
pub(crate) fn graph_hides_static_user(
    model: &Model,
    rule: &Rule,
    graph: &archkeel_model::Graph,
) -> bool {
    let scope = Scope::Rule(model, rule);
    graph.observed().effects().any(|(id, effect)| {
        let can_hide = match effect {
            GapEffect::Edges { .. } | GapEffect::Modules { .. } | GapEffect::EveryModule => true,
            GapEffect::GlobalRead | GapEffect::Symbols { .. } | GapEffect::Layout { .. } => false,
        };
        can_hide && !model.graph().windows().contains_key(id) && !met(effect, scope).is_empty()
    })
}

pub(crate) fn hides_static_user(model: &Model, rule: &Rule) -> bool {
    crate::limits::rule_evidence(model, rule)
        .into_iter()
        .any(|graph| graph_hides_static_user(model, rule, graph))
}

/// The gaps with an effect that hold `rule` in `model`, if any.
pub(crate) fn held(model: &Model, rule: &Rule, browser_reads: &BTreeSet<String>) -> Option<Scoped> {
    let evidence = crate::limits::rule_evidence(model, rule);
    let effects = evidence
        .into_iter()
        .flat_map(|graph| graph.observed().effects());
    scoped_iter(
        effects.filter(|(id, effect)| {
            if matches!(effect, GapEffect::GlobalRead) {
                return !matches!(
                    rule,
                    Rule::NoComponentCycles(_)
                        | Rule::CompleteRequires(_)
                        | Rule::InterfaceBoundary(_)
                ) || !browser_reads.contains(*id);
            }
            !model.graph().windows().contains_key(*id)
        }),
        Scope::Rule(model, rule),
    )
}

pub(crate) fn window_ids<'m, 'r>(
    model: &'m Model,
    rule: &'r Rule,
) -> impl Iterator<Item = &'m str> + use<'m, 'r> {
    crate::limits::rule_evidence(model, rule)
        .into_iter()
        .flat_map(|graph| graph.observed().effects())
        .filter(move |(id, effect)| {
            model.graph().windows().contains_key(*id)
                && !met(effect, Scope::Rule(model, rule)).is_empty()
        })
        .map(|(id, _)| id)
}

/// The applied trojan horse declarations whose stated effect meets what `rule` reads (AD-664): a PASS of
/// the rule holds only under their premise.
pub(crate) fn assumed<'m>(model: &'m Model, rule: &Rule) -> Vec<&'m Applied> {
    let applied = model.graph().trojan_horses().applied().iter();
    // The identity of `typing.Any` rests on every declared site, wherever it is (AD-1640).
    if matches!(rule, Rule::ForbiddenConstruct(rule)
        if rule.constructs().contains(&ConstructKind::AnyAnnotation))
    {
        return applied.collect();
    }
    applied
        .filter(|trojan_horse| {
            !met(trojan_horse.stated_effect(), Scope::Rule(model, rule)).is_empty()
        })
        .collect()
}

/// True when `rule` reads import edges or module code (`UnknownImports` can affect it).
/// Rules that read only layout (`root_layout`, `complete_assignment`) or contract declarations
/// (`layer_order`, `limit`, `signature_conformity`) return false.
pub(crate) fn reads_edges_or_code(model: &Model, rule: &Rule) -> bool {
    reads(model, rule, None).any()
}

pub(crate) fn reads_page_loads(model: &Model, rule: &Rule) -> bool {
    reads(model, rule, None).any()
}

/// An excluded file can hold a rule only if it can change facts in its read set.
pub(crate) fn reads_excluded_sources(model: &Model, rule: &Rule) -> bool {
    let affected = |module| {
        let read = reads(model, rule, module);
        read.layout || read.any()
    };
    let excluded = model.excluded_sources();
    if excluded.is_empty() {
        return affected(None);
    }
    excluded
        .iter()
        .any(|source| affected(source.module.as_ref().map(|name| name.as_str())))
}

/// A run retains all effects except those proved disjoint during verification.
pub(crate) fn every(model: &Model, outside: &BTreeSet<String>) -> Option<Scoped> {
    scoped_iter(
        model.effects().filter(|(id, _)| !outside.contains(*id)),
        Scope::All,
    )
}

/// A closed list of measured modules is necessary. A missing link alone proves nothing.
/// UML has its own read set, so keep its effects until it supplies the same exclusion proof.
pub(crate) fn outside_effects(model: &Model, has_uml: bool) -> BTreeSet<String> {
    if has_uml || !crate::selection::structural(model.contract()) {
        return BTreeSet::new();
    }
    let graph = model.graph();
    let measured: BTreeSet<_> = graph.module_rows().map(|(_, m)| m.name()).collect();
    let loads: BTreeSet<_> = graph
        .observed()
        .runtime_load_gaps()
        .iter()
        .map(String::as_str)
        .collect();
    // The static contract makes no runtime dispatch guarantee. Loader gaps,
    // incomplete collection and every rule-specific hold remain independent.
    if crate::selection::static_structure(model.contract()) {
        return graph
            .windows()
            .keys()
            .filter(|id| !loads.contains(id.as_str()))
            .cloned()
            .collect();
    }
    let mut outside = BTreeSet::new();
    let mut retained = BTreeSet::new();
    for (id, effect) in model.effects() {
        if !graph.windows().contains_key(id) || loads.contains(id) {
            continue;
        }
        let modules = match effect {
            GapEffect::Edges { sources } => sources,
            GapEffect::Modules { modules } | GapEffect::Symbols { modules } => modules,
            GapEffect::Layout { .. } | GapEffect::GlobalRead | GapEffect::EveryModule => {
                retained.insert(id);
                continue;
            }
        };
        if !modules.is_empty()
            && modules.iter().all(|m| measured.contains(m.as_str()))
            && crate::selection::binding_rules(model)
                .all(|rule| met(effect, Scope::Rule(model, rule)).is_empty())
        {
            outside.insert(id.to_owned());
        } else {
            retained.insert(id);
        }
    }
    outside.retain(|id| !retained.contains(id.as_str()));
    outside
}

fn scoped_iter<'a>(
    effects: impl Iterator<Item = (&'a str, &'a GapEffect)>,
    scope: Scope<'_>,
) -> Option<Scoped> {
    let mut ids = Vec::new();
    let mut seen = BTreeSet::new();
    let mut doubts = BTreeSet::new();
    for (id, effect) in effects {
        let met = met(effect, scope);
        if !met.is_empty() {
            if seen.insert(id) {
                ids.push(id.to_owned());
            }
            doubts.extend(met);
        }
    }
    Scoped::of(ids, doubts.into_iter().collect())
}

#[derive(Clone, Copy)]
enum Scope<'a> {
    All,
    Rule(&'a Model, &'a Rule),
}

/// Intersect the effect with the facts needed by the rule or the whole scan.
fn met(effect: &GapEffect, scope: Scope<'_>) -> Vec<Doubt> {
    let selected = |module| match scope {
        Scope::All => ReadSet::ALL,
        Scope::Rule(model, rule) => reads(model, rule, module),
    };
    match effect {
        GapEffect::Edges { sources } => sources
            .iter()
            .map(|name| name.as_str())
            .filter(|module| selected(Some(module)).edges)
            .map(|module| Doubt::Edges(module.to_owned()))
            .collect(),
        GapEffect::Modules { modules } => modules
            .iter()
            .map(|name| name.as_str())
            .filter(|module| selected(Some(module)).any())
            .map(|module| Doubt::Code(module.to_owned()))
            .collect(),
        GapEffect::Symbols { modules } => modules
            .iter()
            .map(|name| name.as_str())
            .filter(|module| selected(Some(module)).code)
            .map(|module| Doubt::Symbols(module.to_owned()))
            .collect(),
        GapEffect::GlobalRead | GapEffect::EveryModule => {
            let read = selected(None);
            if !read.any() {
                Vec::new()
            } else if matches!(effect, GapEffect::EveryModule) {
                vec![Doubt::EveryModule]
            } else if read.written_imports_only {
                Vec::new()
            } else {
                vec![Doubt::GlobalRead]
            }
        }
        GapEffect::Layout { modules } => modules
            .iter()
            .map(|name| name.as_str())
            .filter(|module| selected(Some(module)).layout)
            .map(|module| Doubt::Layout(module.to_owned()))
            .collect(),
    }
}

/// What `rule` reads of `module` in `model`. `None` stands for some module of the reply, so each
/// test of a name holds for it: an effect on every module meets each rule that reads a module.
///
/// The gaps of a mount are the gaps of its domain (`Model::selects`), as for a dynamic import
/// limit (`scope.rs` `dynamic_import`).
fn reads(model: &Model, rule: &Rule, module: Option<&str>) -> ReadSet {
    let read = ReadSet::of_kind(kind_of(rule));
    let claimed = |name: &str| {
        model
            .component_rows()
            .any(|component| claims(component, name))
    };
    // A crossing and a component cycle read an edge only when one component owns each end
    // (`direction::crossings`, `interface.rs`, `component_cycles.rs`). A module that more than
    // one component claims has no owner, but it counts here (the wider reading).
    let owned = module.is_none_or(claimed);
    match rule {
        // The files and their module names below the root or the source (`layout::check`,
        // `assignment::check`): only a layout effect leaves them unknown.
        Rule::RootLayout(rule) => {
            read.in_scope(module.is_none_or(|name| in_scope(name, rule.root().as_text())))
        }
        Rule::CompleteAssignment(rule) => {
            read.in_scope(module.is_none_or(|name| in_scope(name, rule.source().as_text())))
        }
        // The external imports of each module that the rule does not exempt.
        Rule::ExternalDependencyScope(rule) => read.in_scope(module.is_none_or(|name| {
            let exact = rule.exact_sources().iter().any(|e| e.as_text() == name);
            let allowed = rule
                .allowed_sources()
                .iter()
                .any(|allowed| in_scope(name, allowed.as_text()));
            !exact && !allowed
        })),
        Rule::CompleteExternalScope(rule) => {
            read.in_scope(module.is_none_or(|name| sourced(rule.source().as_text(), name)))
        }
        // The edges of the source side; a module without one owner can be on either side. A
        // `target_symbol` reads the members of the target and each binding on the way to it.
        // A chain can run through any module, so an `indirect` rule reads the edges of each one
        // (AD-1085). `allowed_sources` exempts only the first module of a chain.
        Rule::ForbiddenDependency(rule) if *rule.indirect() => ReadSet {
            code: false,
            ..read
        },
        Rule::ForbiddenDependency(rule) => {
            let [sources, _] = dependency_sides(rule);
            let unowned = |name: &str| owner_of(model, name).is_none();
            let exempt = |name: &str| rule.allowed_sources().iter().any(|a| a.as_text() == name);
            ReadSet {
                edges: module
                    .is_none_or(|name| (sources.matches(name) || unowned(name)) && !exempt(name)),
                code: rule.target_symbol().is_some(),
                ..read
            }
        }
        Rule::SiblingIsolation(rule) => read.in_scope(
            module.is_none_or(|name| rule.members().iter().any(|m| in_scope(name, m.as_text()))),
        ),
        // The `through` ports are members of the modules of each component.
        Rule::CompleteRequires(_) => read.in_scope(owned),
        // A publication route can go through any module.
        Rule::InterfaceBoundary(_) => ReadSet {
            edges: owned,
            ..read
        },
        // A module cycle can close through any module.
        Rule::NoComponentCycles(rule) => {
            read.in_scope(*rule.level() == CycleLevel::Module || owned)
        }
        // The constructs of the modules of the source. A selector reads the bindings of each
        // module. No proof yet that an effect on the edges leaves the constructs known.
        Rule::ForbiddenConstruct(rule) => {
            let selected = rule.selector().is_some()
                || module.is_none_or(|name| sourced(rule.source().as_text(), name));
            read.in_scope(selected)
        }
        Rule::LayerOrder(_)
        | Rule::Limit(_)
        | Rule::UnusedPublic(_)
        | Rule::SignatureConformity(_) => read,
    }
}

/// True when a rule `source` can select `module`: the module lies below the source.
fn sourced(source: &str, module: &str) -> bool {
    in_scope(module, source)
}

/// True when any profile in `rule`'s scope reports page loads.
pub(crate) fn reads_profile_page_loads(model: &Model, rule: &Rule) -> bool {
    reads_page_loads(model, rule)
        && crate::limits::rule_evidence(model, rule)
            .iter()
            .any(|g| g.observed().has_page_loads())
}

#[cfg(test)]
#[path = "../tests/unit/gap_effects_tests.rs"]
pub(crate) mod tests;
