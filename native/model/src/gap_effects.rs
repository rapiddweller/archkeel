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

use archkeel_contract::{kind_of, CycleLevel, Rule, RuleKind};
use archkeel_facts::data::GapEffect;

use crate::door_reach::Applied;
use crate::gap_class::{Doubt, EffectGap, Scoped};
use crate::model::Model;
use crate::ownership::{claims, in_scope, owner_of};
use crate::selection;

/// The facts of one module that a rule reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ReadSet {
    /// The import edges that leave the module.
    edges: bool,
    /// The code of the module: its members, its positions and its constructs.
    code: bool,
    /// The file of the module and its place in the layout (`L`).
    layout: bool,
}

impl ReadSet {
    const BOTH: ReadSet = ReadSet {
        edges: true,
        code: true,
        layout: false,
    };
    /// Each fact of each module: the run reads all of them.
    const ALL: ReadSet = ReadSet {
        edges: true,
        code: true,
        layout: true,
    };

    fn of_kind(kind: RuleKind) -> Self {
        use RuleKind as K;
        match kind {
            K::RootLayout | K::CompleteAssignment => Self {
                layout: true,
                ..Self::default()
            },
            K::LayerOrder | K::FileSize => Self::default(),
            K::ExternalDependencyScope
            | K::CompleteExternalScope
            | K::SiblingIsolation
            | K::NoComponentCycles => Self {
                edges: true,
                ..Self::default()
            },
            K::ForbiddenDependency
            | K::CompleteRequires
            | K::InterfaceBoundary
            | K::ForbiddenConstruct
            | K::UnusedPublic => Self::BOTH,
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
#[derive(Clone, Copy, serde::Serialize)]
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

/// The gaps with an effect that hold `rule` in `model`, if any.
pub(crate) fn held(model: &Model, rule: &Rule) -> Option<Scoped> {
    scoped(
        model,
        |gap| !model.graph().windows().contains_key(&gap.id),
        |module| reads(model, rule, module),
    )
}

pub(crate) fn window_ids<'m, 'r>(
    model: &'m Model,
    rule: &'r Rule,
) -> impl Iterator<Item = &'m str> + use<'m, 'r> {
    let reads = move |module: Option<&str>| reads(model, rule, module);
    model
        .graph()
        .observed()
        .effect_gaps
        .iter()
        .filter(move |gap| {
            model.graph().windows().contains_key(&gap.id) && !met(&gap.effect, &reads).is_empty()
        })
        .map(|gap| gap.id.as_str())
}

/// The applied trojan horse declarations whose stated effect meets what `rule` reads (AD-664): a PASS of
/// the rule holds only under their premise.
pub(crate) fn assumed<'m>(model: &'m Model, rule: &Rule) -> Vec<&'m Applied> {
    let reads = |module: Option<&str>| reads(model, rule, module);
    let applied = model.graph().trojan_horses().applied().iter();
    // The identity of `typing.Any` rests on every declared site, wherever it is (AD-1640).
    if matches!(rule, Rule::ForbiddenConstruct(rule)
        if rule.constructs().iter().any(|c| crate::limits::word(c) == "any_annotation"))
    {
        return applied.collect();
    }
    applied
        .filter(|trojan_horse| !met(&trojan_horse.stated, &reads).is_empty())
        .collect()
}

/// True when `rule` reads only the files and the layout of the modules (`L`): `root_layout` and
/// `complete_assignment`. An unresolved import that no gap names is an unknown edge. It leaves the
/// files and their owners known, as a resolution gap does (`gap_class.rs`).
pub(crate) fn reads_layout_only(model: &Model, rule: &Rule) -> bool {
    let read = reads(model, rule, None);
    read.layout && !read.any()
}

impl Model {
    /// An excluded file can hold a rule only if it can change facts in its read set.
    pub fn reads_excluded_sources(&self, rule: &Rule) -> bool {
        let (roots, exact) = self.parent_scopes();
        let selects = |name: &str| {
            !self.is_mount()
                || roots.iter().any(|root| in_scope(name, root))
                || exact.iter().any(|module| module == name)
        };
        // The observed domain cannot decide membership for a file the collector did not read.
        let affected = |module| {
            let read = read_set(self, rule, module, selects);
            read.layout || read.any()
        };
        let excluded = self.excluded_sources();
        if excluded.is_empty() {
            return affected(None);
        }
        excluded
            .iter()
            .any(|source| affected(source.module.as_ref().map(|name| name.as_str())))
    }
}

/// Each gap with an effect: with one, the scope of the whole run is not complete.
pub(crate) fn every(model: &Model, includes_window: impl Fn(&GapEffect) -> bool) -> Option<Scoped> {
    scoped(
        model,
        |gap| {
            model
                .graph()
                .windows()
                .get(&gap.id)
                .is_none_or(|window| window.approval.is_none() && includes_window(&gap.effect))
        },
        |_| ReadSet::ALL,
    )
}

pub(crate) fn outgoing_edges(effect: &GapEffect) -> bool {
    matches!(effect, GapEffect::Edges { .. })
}

fn scoped(
    model: &Model,
    include: impl Fn(&EffectGap) -> bool,
    reads: impl Fn(Option<&str>) -> ReadSet,
) -> Option<Scoped> {
    let mut ids = Vec::new();
    let mut doubts = BTreeSet::new();
    for gap in model
        .graph()
        .observed()
        .effect_gaps
        .iter()
        .filter(|gap| include(gap))
    {
        let met = met(&gap.effect, &reads);
        if !met.is_empty() {
            ids.push(gap.id.clone());
            doubts.extend(met);
        }
    }
    Scoped::of(ids, doubts.into_iter().collect())
}

/// The facts that `effect` leaves unknown and that `reads` reads.
fn met(effect: &GapEffect, reads: &impl Fn(Option<&str>) -> ReadSet) -> Vec<Doubt> {
    match effect {
        GapEffect::Edges { sources } => sources
            .iter()
            .map(|name| name.as_str())
            .filter(|module| reads(Some(module)).edges)
            .map(|module| Doubt::Edges(module.to_owned()))
            .collect(),
        GapEffect::Modules { modules } => modules
            .iter()
            .map(|name| name.as_str())
            .filter(|module| reads(Some(module)).any())
            .map(|module| Doubt::Code(module.to_owned()))
            .collect(),
        GapEffect::Symbols { modules } => modules
            .iter()
            .map(|name| name.as_str())
            .filter(|module| reads(Some(module)).code)
            .map(|module| Doubt::Symbols(module.to_owned()))
            .collect(),
        GapEffect::EveryModule if reads(None).any() => vec![Doubt::EveryModule],
        GapEffect::EveryModule => Vec::new(),
        GapEffect::Layout { modules } => modules
            .iter()
            .map(|name| name.as_str())
            .filter(|module| reads(Some(module)).layout)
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
    read_set(model, rule, module, |name| model.selects(name))
}

fn read_set(
    model: &Model,
    rule: &Rule,
    module: Option<&str>,
    selects: impl Fn(&str) -> bool,
) -> ReadSet {
    let read = ReadSet::of_kind(kind_of(rule));
    let claimed = |name: &str| {
        model
            .components()
            .iter()
            .any(|(_, component)| claims(component, name))
    };
    // A crossing and a component cycle read an edge only when one component owns each end
    // (`direction::crossings`, `interface.rs`, `component_cycles.rs`). A module that more than
    // one component claims has no owner, but it counts here (the wider reading).
    let owned = module.is_none_or(claimed);
    match rule {
        // The files and their module names below the root or the source (`layout::check`,
        // `assignment::check`): only a layout effect leaves them unknown.
        Rule::RootLayout(rule) => read.in_scope(
            module.is_none_or(|name| selects(name) && in_scope(name, rule.root().as_text())),
        ),
        Rule::CompleteAssignment(rule) => read.in_scope(
            module.is_none_or(|name| selects(name) && in_scope(name, rule.source().as_text())),
        ),
        // The external imports of each module that the rule does not exempt.
        Rule::ExternalDependencyScope(rule) => read.in_scope(module.is_none_or(|name| {
            let exact = rule.exact_sources().iter().any(|e| e.as_text() == name);
            let allowed = rule
                .allowed_sources()
                .iter()
                .any(|allowed| in_scope(name, allowed.as_text()));
            selects(name) && !exact && !allowed
        })),
        Rule::CompleteExternalScope(rule) => read.in_scope(
            module
                .is_none_or(|name| selects(name) && sourced(model, rule.source().as_text(), name)),
        ),
        // The edges of the source side; a module without one owner can be on either side. A
        // `target_symbol` reads the members of the target and each binding on the way to it.
        // A chain can run through any module, so an `indirect` rule reads the edges of each one
        // (AD-1085). `allowed_sources` exempts only the first module of a chain.
        Rule::ForbiddenDependency(rule) if *rule.indirect() => ReadSet {
            code: false,
            ..read.in_scope(module.is_none_or(selects))
        },
        Rule::ForbiddenDependency(rule) => {
            let [sources, _] = selection::dependency_sides(rule, model.contract().components());
            let unowned = |name: &str| owner_of(model.components(), name).is_none();
            let exempt = |name: &str| rule.allowed_sources().iter().any(|a| a.as_text() == name);
            ReadSet {
                edges: module.is_none_or(|name| {
                    selects(name) && (sources.matches(name) || unowned(name)) && !exempt(name)
                }),
                code: rule.target_symbol().is_some(),
                ..read
            }
        }
        Rule::SiblingIsolation(rule) => read.in_scope(module.is_none_or(|name| {
            let member = rule.members().iter().any(|m| in_scope(name, m.as_text()));
            selects(name) && member
        })),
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
                || module.is_none_or(|name| {
                    selects(name) && sourced(model, rule.source().as_text(), name)
                });
            read.in_scope(selected)
        }
        Rule::LayerOrder(_) | Rule::FileSize(_) | Rule::UnusedPublic(_) => read,
    }
}

/// True when a rule `source` can select `module`: the module lies below the source, or a
/// component that declares the source as a package claims it (`ownership::source_modules`).
fn sourced(model: &Model, source: &str, module: &str) -> bool {
    in_scope(module, source)
        || model.components().iter().any(|(_, component)| {
            component.packages().iter().any(|p| p.as_text() == source) && claims(component, module)
        })
}

#[cfg(test)]
#[path = "gap_effects_tests.rs"]
pub(crate) mod tests;
