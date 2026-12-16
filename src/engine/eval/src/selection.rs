// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The sides of a dependency rule and the components of a `layer_order` rule (slices S4 and S5,
//! AD-378, AD-380). The subject check, the profile limits, the scope proof and the import
//! matchers read the same selection, so this module reads only the contract.
//!
//! Reference engine: `ir/dependency.py:111` `DependencySelector.select` with `component_pair`,
//! and `check/evaluation/rules.py:1990` `_layer_order_components`.

use archkeel_contract::{
    Component, Contract, ContractMode, ForbiddenConstruct, ForbiddenDependency, LayerOrder, Rule,
    Selector, SelectorMatch,
};

use archkeel_model::{in_scope, Graph, Model};

/// The same binding rules supply the individual decisions and the run proof.
/// The construct matcher supplies coverage to avoid a dependency cycle.
pub(crate) fn binding_rules(
    model: &Model,
    covers: fn(&Model, &ForbiddenConstruct, &ForbiddenConstruct) -> bool,
) -> impl Iterator<Item = &Rule> {
    let written = model.contract().rules();
    let remaining = model.default_rules().iter().filter(move |rule| {
        let Rule::ForbiddenConstruct(default) = rule else {
            return true;
        };
        !structural(model.contract())
            && !written.iter().filter(|rule| archkeel_contract::is_binding(rule)).any(
                |rule| matches!(rule, Rule::ForbiddenConstruct(spec) if covers(model, spec, default)),
            )
    });
    written
        .iter()
        .filter(|rule| archkeel_contract::is_binding(rule))
        .chain(remaining)
}

pub(crate) fn structural(contract: &Contract) -> bool {
    matches!(
        contract.contract_mode(),
        Some(ContractMode::Structural | ContractMode::StaticStructure)
    )
}

pub(crate) fn static_structure(contract: &Contract) -> bool {
    contract.contract_mode() == &Some(ContractMode::StaticStructure)
}

/// A rule source that names a declared package selects the component's modules.
pub(crate) fn source_has_modules(graph: &Graph, source: &str) -> bool {
    graph
        .module_rows()
        .any(|(_, module)| in_scope(module.name(), source))
}

pub(crate) use archkeel_model::ModuleSelection as Selection;

/// The two sides of a forbidden dependency, by the selectors that the rule states.
pub(crate) fn dependency_sides(rule: &ForbiddenDependency) -> [Selection<'_>; 2] {
    [
        literal(rule.source().as_text(), *rule.source_match()),
        literal(rule.target().as_text(), *rule.target_match()),
    ]
}

fn literal(name: &str, mode: SelectorMatch) -> Selection<'_> {
    match mode {
        SelectorMatch::Exact => Selection::Exact(name),
        SelectorMatch::Prefix => Selection::Prefix(name),
    }
}

/// The components of a `layer_order` rule (`_layer_order_components`): the selected components
/// in contract order. Cross-part/external `requires` targets outside `rule.components()` are
/// governed by boundary rules rather than this rule's internal layers.
pub(crate) fn layer_components<'c>(
    contract: &'c Contract,
    rule: &LayerOrder,
) -> Vec<&'c Component> {
    contract
        .components()
        .iter()
        .filter(|component| {
            rule.components()
                .as_ref()
                .is_none_or(|labels| labels.contains(component.label()))
        })
        .collect()
}

/// One exception entry of a rule that no subject uses (AD-1070).
pub(crate) struct UnusedAllowance {
    /// The contract field that holds the entry.
    pub field: &'static str,
    /// The position of the entry in the field.
    pub index: usize,
    /// The text of the entry.
    pub entry: String,
}

/// Keep the contract position even when earlier entries matched.
pub(crate) fn unused_entries<'a>(
    field: &'static str,
    entries: impl Iterator<Item = (usize, &'a Selector)> + 'a,
) -> impl Iterator<Item = UnusedAllowance> + 'a {
    entries.map(move |(index, entry)| UnusedAllowance {
        field,
        index,
        entry: entry.as_text().to_owned(),
    })
}

/// Candidates with no observed subject. Each rule checks its own gaps.
pub(crate) fn unused_by_module<'a>(
    allowed: &'a [Selector],
    exact: &'a [Selector],
    modules: &'a [&str],
) -> impl Iterator<Item = UnusedAllowance> + 'a {
    let scopes = allowed
        .iter()
        .enumerate()
        .filter(move |(_, entry)| !modules.iter().any(|m| in_scope(m, entry.as_text())));
    let names = exact
        .iter()
        .enumerate()
        .filter(move |(_, entry)| !modules.contains(&entry.as_text()));
    unused_entries("allowed_sources", scopes).chain(unused_entries("exact_sources", names))
}
