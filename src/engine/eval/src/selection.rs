// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Binding rules, dependency sides and the components of a `layer_order` rule (AD-378, AD-380).
//! The evaluator, scope proof and import matchers read the same selection.
//!
//! Reference engine: `ir/dependency.py:111` `DependencySelector.select` with `component_pair`,
//! and `check/evaluation/rules.py:1990` `_layer_order_components`.

use archkeel_contract::{
    Component, Contract, ContractMode, DecidedBy, ForbiddenConstruct, ForbiddenDependency,
    LayerOrder, Rule, Selector, SelectorMatch,
};

use archkeel_model::{in_scope, Graph, Model};

/// Hygiene pointers must keep the original position, including preceding observations.
pub(crate) fn binding_positions(contract: &Contract) -> impl Iterator<Item = (usize, &Rule)> {
    contract
        .rules()
        .iter()
        .enumerate()
        .filter(|(_, rule)| archkeel_contract::is_binding(rule))
}

/// Only binding declarations can impose a requirement on another rule.
pub(crate) fn binding_written(contract: &Contract) -> impl Iterator<Item = &Rule> {
    binding_positions(contract).map(|(_, rule)| rule)
}

/// The same binding rules supply the individual decisions and the run proof.
pub(crate) fn binding_rules(model: &Model) -> impl Iterator<Item = &Rule> {
    let defaults = model
        .default_rules()
        .iter()
        .filter(|rule| archkeel_contract::is_binding(rule));
    let remaining = defaults.filter(move |rule| {
        let Rule::ForbiddenConstruct(default) = rule else {
            return true;
        };
        !binding_written(model.contract()).any(|rule| {
            matches!(rule, Rule::ForbiddenConstruct(spec) if replaces_default(model, spec, default))
        })
    });
    binding_written(model.contract()).chain(remaining)
}

/// Only an equally strict rule in the same scope can replace a default. A selector,
/// prefix or group waiver cannot grant a default permission.
pub(crate) fn replaces_default(
    model: &Model,
    written: &ForbiddenConstruct,
    default: &ForbiddenConstruct,
) -> bool {
    if written.source() != default.source()
        || written.selector().is_some()
        || !written.allowed_sources().is_empty()
        || !default
            .constructs()
            .iter()
            .all(|kind| written.constructs().contains(kind))
    {
        return false;
    }
    written.exact_sources().is_empty()
        || (written.constructs().len() == 1
            && *written.head().decided_by() == DecidedBy::Architect
            && written.exact_sources().iter().all(|owner| {
                in_scope(owner.as_text(), written.source().as_text())
                    && model.graph().constructs().unique_callable(owner.as_text())
            }))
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
