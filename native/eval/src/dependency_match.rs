// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The import matchers of the direction rule kinds (slice S5, AD-380).
//!
//! Apply dependency selectors to Model's import evidence.
//!
//! Reference engine: `check/evaluation/rule_support.py:98` `_forbidden_dependency_verdicts`,
//! `ir/dependency.py:111` `DependencySelector.select`, `check/evaluation/rules.py:1387`
//! `_sibling_violations`, `rules.py:1827` `_requires_import_verdicts` and `ir/model.py:318`
//! `requires_covers`, `:340` `_required_port_assessment`, `:356` `requires_import_assessment`.

use archkeel_contract::{ForbiddenDependency, SiblingIsolation};
use archkeel_model::{in_scope, shortest_import_chains, Import, Model, Producer};
use std::collections::BTreeSet;

use crate::selection::{dependency_sides, unused_entries, UnusedAllowance};

/// The imports that a `forbidden_dependency` rule names before its `allowed_sources` apply. A mount
/// judges only the imports whose source lies in its domain (AD-385).
pub(crate) fn named_imports<'m>(
    model: &'m Model,
    rule: &'m ForbiddenDependency,
) -> impl Iterator<Item = &'m Import> {
    let [sources, targets] = dependency_sides(rule, model.contract().components());
    let trusted = model.graph().settings().producer() == Producer::Trusted;
    let origins: BTreeSet<_> = model
        .graph()
        .written_doors()
        .into_iter()
        .filter(|_| rule.target_symbol().is_some())
        .flat_map(|doors| doors.reexport_users())
        .filter(|(_, module, _)| targets.matches(module))
        .map(|(import, _, _)| import.id().to_owned())
        .collect();
    let candidates: BTreeSet<_> = rule
        .target_symbol()
        .as_deref()
        .into_iter()
        .flat_map(|symbol| {
            model
                .graph()
                .written_doors()
                .into_iter()
                .flat_map(move |doors| doors.possible_reexport_names(symbol))
        })
        .filter(|(_, module)| targets.matches(module))
        .map(|(import, _)| import.id().to_owned())
        .collect();
    model.graph().imports().iter().filter(move |import| {
        model.selects(import.source_module())
                && sources.matches(import.source_module())
                && (targets.matches(import.target_module())
                    || origins.contains(import.id())
                    || candidates.contains(import.id()))
                && !(import.under_type_checking() && !rule.include_type_checking())
                // Only a linked reply distinguishes a written name from an inferred receiver.
                && (!rule.source_symbol_only() || trusted && import.written_name())
    })
}

/// The selected imports and whether each names the specified target. An unrestricted target
/// matches every selected import. `None` means the binding evidence cannot identify the name.
pub(crate) fn forbidden<'m>(
    model: &Model,
    rule: &ForbiddenDependency,
    imports: &[&'m Import],
) -> Vec<(&'m Import, Option<bool>)> {
    let allowed = |module: &str| rule.allowed_sources().iter().any(|a| a.as_text() == module);
    let target = rule
        .target_symbol()
        .as_deref()
        .map(|symbol| (symbol, model.graph().renamed(symbol)));
    let [_, targets] = dependency_sides(rule, model.contract().components());
    let possible: BTreeSet<_> = rule
        .target_symbol()
        .as_deref()
        .into_iter()
        .flat_map(|symbol| {
            model
                .graph()
                .written_doors()
                .into_iter()
                .flat_map(move |doors| doors.possible_reexport_names(symbol))
        })
        .filter(|(_, module)| targets.matches(module))
        .map(|(import, _)| import.id().to_owned())
        .collect();
    imports
        .iter()
        .copied()
        .filter(|import| !allowed(import.source_module()))
        .map(|import| {
            // AD-434: named type publication does not lift dependency symbol limits.
            let named = target.map_or(Some(true), |(symbol, renamed)| {
                names_symbol(import, symbol, renamed).filter(|&matches| {
                    matches
                        || !possible.contains(import.id())
                            && import.symbols_known()
                            && (!import.under_type_checking() || import.symbol().is_none())
                })
            });
            (import, named)
        })
        .collect()
}

/// True when an import that the scan cannot resolve can come from a module below `scope`. The
/// import can be the subject that an exception entry names, so the entry is not reported.
pub(crate) fn unresolved(model: &Model, scope: &str) -> bool {
    let limits = model.graph().observed().dynamic_imports();
    let below = |module: &str| in_scope(module, scope);
    limits
        .iter()
        .any(|limit| limit.source.as_deref().is_none_or(below))
}

/// The `allowed_sources` entries of a `forbidden_dependency` rule that name no import (AD-1070).
pub(crate) fn unused_dependency_allowances(
    model: &Model,
    rule: &ForbiddenDependency,
    imports: &[&Import],
    chains: &std::collections::BTreeMap<&str, Vec<&Import>>,
) -> Vec<UnusedAllowance> {
    let used = |entry: &str| {
        unresolved(model, entry)
            || imports.iter().any(|i| i.source_module() == entry)
            || chains.contains_key(entry)
    };
    unused_entries("allowed_sources", rule.allowed_sources(), used)
}

/// The shortest chain of imports from each source module that reaches the target side only through
/// other modules, for an `indirect` rule. A source module with a direct import of the target has its
/// direct judgement and no chain. The next hop is the smallest module name on a shortest path, and
/// the import of a hop is the one with the smallest id, so one run gives one chain (AD-1085).
pub(crate) fn forbidden_chains<'m>(
    model: &'m Model,
    rule: &ForbiddenDependency,
) -> std::collections::BTreeMap<&'m str, Vec<&'m Import>> {
    let [sources, targets] = dependency_sides(rule, model.contract().components());
    shortest_import_chains(
        model.graph(),
        |import| {
            model.selects(import.source_module())
                && (!import.under_type_checking() || *rule.include_type_checking())
        },
        |name, length| length >= 2 && sources.matches(name),
        |name| targets.matches(name),
    )
}

/// Whether any observation names or declares `symbol` on the selected target side.
pub(crate) fn target_symbol_observed(
    model: &Model,
    targets: &crate::selection::Selection<'_>,
    symbol: &str,
) -> bool {
    let renamed = model.graph().renamed(symbol);
    let imported = model.graph().imports().iter().any(|import| {
        targets.matches(import.target_module())
            && names_symbol(import, symbol, renamed) != Some(false)
    });
    imported
        || model
            .graph()
            .declared(|module| targets.matches(module), symbol)
}

/// Whether an import names the item `symbol` (AD-668): by its own name, or by a re-export whose
/// route passes that name (`pub use vocab::Profile as Lang`). `None` when the import may name it
/// and the facts do not tell: a glob (`*`) takes names that the scan does not list, and a route
/// that the collector does not prove to its end may reach a later hop of that name. Such a hop
/// needs a record that binds `symbol` under another name (`renamed`), so without one the name of
/// the import is the name of its item.
fn names_symbol(import: &Import, symbol: &str, renamed: bool) -> Option<bool> {
    let hop_named = |hop: &String| hop.rsplit_once('.').is_some_and(|(_, name)| name == symbol);
    match import.symbol() {
        Some(name) if name == symbol => Some(true),
        _ if import.reexport_chain().iter().any(hop_named) => Some(true),
        Some("*") => None,
        Some(_) if renamed && !import.route_complete() => None,
        _ => Some(false),
    }
}

/// Each import from one member of a `sibling_isolation` rule to another member, with the member
/// of its source. The rule rejects each of them.
pub(crate) fn peers<'m>(
    model: &'m Model,
    rule: &'m SiblingIsolation,
) -> Vec<(&'m Import, &'m str)> {
    let member = |module: &str| {
        rule.members()
            .iter()
            .map(|m| m.as_text())
            .find(|m| in_scope(module, m))
    };
    model
        .graph()
        .imports()
        .iter()
        .filter(|import| model.selects(import.source_module()))
        .filter_map(|import| {
            let source = member(import.source_module())?;
            let target = member(import.target_module())?;
            let hidden = import.under_type_checking() && !rule.include_type_checking();
            (source != target && !hidden).then_some((import, source))
        })
        .collect()
}
