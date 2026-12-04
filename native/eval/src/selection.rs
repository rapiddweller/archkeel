// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The sides of a dependency rule and the components of a `layer_order` rule (slices S4 and S5,
//! AD-378, AD-380). The subject check, the profile limits, the scope proof and the import
//! matchers read the same selection, so this module reads only the contract.
//!
//! Reference engine: `ir/dependency.py:111` `DependencySelector.select` with `component_pair`,
//! and `check/evaluation/rules.py:1990` `_layer_order_components`.

use std::collections::HashMap;

use archkeel_contract::{
    Component, ComponentLabel, Contract, ForbiddenDependency, LayerOrder, Selector, SelectorMatch,
    TargetKind,
};

use archkeel_model::{claims, in_scope, Model};

/// A rule source that names a declared package selects the component's modules.
pub(crate) fn source_has_modules(model: &Model, source: &str) -> bool {
    let components = model.contract().components();
    let owner = components.iter().rev().find(|c| {
        c.packages()
            .iter()
            .any(|package| package.as_text() == source)
    });
    let owner =
        owner.and_then(|owner| components.iter().rev().find(|c| c.label() == owner.label()));
    model
        .graph()
        .module_rows()
        .filter(|(id, _)| model.holds(*id))
        .any(|(_, module)| {
            owner.map_or_else(
                || in_scope(module.name(), source),
                |c| claims(c, module.name()),
            )
        })
}

/// The modules that one side of a dependency rule selects (`ModuleSelection`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Selection<'c> {
    packages: Vec<&'c str>,
    exact: Vec<&'c str>,
}

impl<'c> Selection<'c> {
    /// True when the side selects `module` (`module_in_ownership`).
    pub(crate) fn matches(&self, module: &str) -> bool {
        self.exact.contains(&module) || self.packages.iter().any(|p| in_scope(module, p))
    }
}

/// The source and the target side of a `forbidden_dependency` rule (`forbidden_dependency_scopes`,
/// `DependencySelector.select`): a whole-package module ban whose source and target each name a
/// package of exactly one component selects the whole ordered component pair; any other rule
/// selects its own names. The subject check and the matcher read the same sides.
pub(crate) fn dependency_sides<'a>(
    rule: &'a ForbiddenDependency,
    components: &'a [Component],
) -> [Selection<'a>; 2] {
    let source = rule.source().as_text();
    let target = rule.target().as_text();
    let whole = rule.target_symbol().is_none()
        && *rule.source_match() == SelectorMatch::Prefix
        && *rule.target_match() == SelectorMatch::Prefix
        && *rule.target_kind() == TargetKind::Module;
    if whole {
        // `component_pair`: one owner label each, by an exact package; the last component of a
        // label gives its modules.
        let owners_of = |name: &str| {
            let mut labels: Vec<&str> = components
                .iter()
                .filter(|component| component.packages().iter().any(|p| p.as_text() == name))
                .map(|component| component.label().as_text())
                .collect();
            labels.sort_unstable();
            labels.dedup();
            labels
        };
        if let ([source_label], [target_label]) =
            (owners_of(source).as_slice(), owners_of(target).as_slice())
        {
            let by_label: HashMap<&str, &Component> = components
                .iter()
                .map(|component| (component.label().as_text(), component))
                .collect();
            if let (Some(source), Some(target)) =
                (by_label.get(source_label), by_label.get(target_label))
            {
                return [owned(source), owned(target)];
            }
        }
    }
    [
        literal(source, *rule.source_match()),
        literal(target, *rule.target_match()),
    ]
}

fn owned(component: &Component) -> Selection<'_> {
    Selection {
        packages: component.packages().iter().map(|p| p.as_text()).collect(),
        exact: component
            .exact_modules()
            .iter()
            .map(|p| p.as_text())
            .collect(),
    }
}

fn literal(name: &str, mode: SelectorMatch) -> Selection<'_> {
    match mode {
        SelectorMatch::Exact => Selection {
            packages: Vec::new(),
            exact: vec![name],
        },
        SelectorMatch::Prefix => Selection {
            packages: vec![name],
            exact: Vec::new(),
        },
    }
}

/// The components of a `layer_order` rule (`_layer_order_components`): the selected sources
/// and the components that they require, in contract order.
pub(crate) fn layer_components<'c>(
    contract: &'c Contract,
    rule: &LayerOrder,
) -> Vec<&'c Component> {
    let selected = |component: &Component| {
        rule.components()
            .as_ref()
            .is_none_or(|labels| labels.contains(component.label()))
    };
    let sources: Vec<&Component> = contract
        .components()
        .iter()
        .filter(|c| selected(c))
        .collect();
    let targets: Vec<&ComponentLabel> = sources
        .iter()
        .flat_map(|component| component.requires().iter().flatten())
        .map(|entry| entry.component())
        .collect();
    contract
        .components()
        .iter()
        .filter(|c| sources.iter().any(|s| s.id() == c.id()) || targets.contains(&c.label()))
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

/// Each entry of `field` that `used` does not accept.
pub(crate) fn unused_entries(
    field: &'static str,
    entries: &[Selector],
    used: impl Fn(&str) -> bool,
) -> Vec<UnusedAllowance> {
    let rows = entries.iter().enumerate();
    let unused = rows.filter(|(_, entry)| !used(entry.as_text()));
    let entry = |(index, entry): (usize, &Selector)| UnusedAllowance {
        field,
        index,
        entry: entry.as_text().to_owned(),
    };
    unused.map(entry).collect()
}

/// Both entry fields of a rule against the modules of its subjects: `allowed_sources` by scope,
/// `exact_sources` by name. `hidden` names an entry that a gap of the scan can use.
pub(crate) fn unused_by_module(
    allowed: &[Selector],
    exact: &[Selector],
    modules: &[&str],
    hidden: impl Fn(&str) -> bool,
) -> Vec<UnusedAllowance> {
    let by_scope = |entry: &str| hidden(entry) || modules.iter().any(|m| in_scope(m, entry));
    let by_name = |entry: &str| hidden(entry) || modules.contains(&entry);
    let mut found = unused_entries("allowed_sources", allowed, by_scope);
    found.extend(unused_entries("exact_sources", exact, by_name));
    found
}

#[cfg(test)]
#[test]
fn a_rule_source_uses_the_last_component_that_declares_the_package() {
    use serde_json::json;

    let reply = crate::tests::reply(|_| {}).unwrap();
    for (second, found) in [("shop.missing", false), ("shop.src.presentation", true)] {
        let contract = crate::tests::contract(|contract| {
            contract["components"][0]["packages"] = json!(["shop.logical", "shop.src.main_x2e_ts"]);
            contract["components"][1]["packages"] = json!(["shop.logical", second]);
        })
        .unwrap();
        let model = Model::derive(&contract, &reply, crate::tests::shop_settings()).unwrap();
        assert_eq!(source_has_modules(&model, "shop.logical"), found);
        assert!(source_has_modules(&model, "shop.src.main_x2e_ts"));
    }
}
