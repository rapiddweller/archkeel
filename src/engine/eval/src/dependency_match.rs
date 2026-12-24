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
use std::collections::{BTreeMap, BTreeSet};

use crate::observable::{Open, Relation, Target};
use crate::selection::{dependency_sides, unused_entries, UnusedAllowance};

/// Select imports before applying `allowed_sources`. `None` means the binding is unproven.
pub(crate) fn named_imports<'m>(
    model: &'m Model,
    rule: &ForbiddenDependency,
) -> Vec<(&'m Import, Option<bool>)> {
    let [sources, targets] = dependency_sides(rule);
    let outside = Target::forbidden(model, rule);
    let graph = model.graph();
    let target = rule
        .target_symbol()
        .as_deref()
        .map(|symbol| (symbol, graph.renamed(symbol)));
    let origins: BTreeSet<_> = graph
        .written_door_sets()
        .filter(|_| target.is_some())
        .flat_map(|doors| doors.reexport_users())
        .filter(|(_, module, _)| targets.matches(module))
        .map(|(import, _, _)| import.id().to_owned())
        .collect();
    let candidates: BTreeSet<_> = target
        .into_iter()
        .flat_map(|(symbol, _)| {
            graph
                .written_door_sets()
                .flat_map(move |doors| doors.possible_reexport_names(symbol))
        })
        .filter(|(_, module)| targets.matches(module))
        .map(|(import, _)| import.id().to_owned())
        .collect();
    graph
        .imports()
        .iter()
        .filter(|import| {
            sources.matches(import.source_module())
                && (outside.relation(import) == Relation::Inside
                    || origins.contains(import.id())
                    || candidates.contains(import.id()))
                && examined(model, rule, import)
        })
        .map(|import| {
            // AD-434: named type publication does not lift dependency symbol limits.
            let named = target.map_or(Some(true), |(symbol, renamed)| {
                if outside.through_symbol(import) {
                    return None;
                }
                names_symbol(import, symbol, renamed).filter(|&matches| {
                    matches
                        || !candidates.contains(import.id())
                            && import.symbols_known()
                            && (!import.under_type_checking() || import.symbol().is_none())
                })
            });
            (import, named)
        })
        .collect()
}

/// Whether the options of the rule keep this import.
fn examined(model: &Model, rule: &ForbiddenDependency, import: &Import) -> bool {
    let trusted = model.graph().settings().producer() == Producer::Trusted;
    !(import.under_type_checking() && !rule.include_type_checking())
        // Only a linked reply distinguishes a written name from an inferred receiver.
        && (!rule.source_symbol_only() || trusted && import.written_name())
}

/// The sources that can use the target through an import that does not name it, each with the
/// reason (#3088). With `indirect`, a source that reaches such an import counts too.
pub(crate) fn open_sources<'m>(
    model: &'m Model,
    rule: &ForbiddenDependency,
) -> BTreeMap<&'m str, BTreeSet<Open>> {
    let [sources, _] = dependency_sides(rule);
    let target = Target::forbidden(model, rule);
    let mut ends: BTreeMap<Open, BTreeSet<&str>> = BTreeMap::new();
    let mut open: BTreeMap<&str, BTreeSet<Open>> = BTreeMap::new();
    for import in model.graph().imports() {
        let Relation::Possible(cause) = target.relation(import) else {
            continue;
        };
        ends.entry(cause).or_default().insert(import.id());
        if sources.matches(import.source_module()) && examined(model, rule, import) {
            open.entry(import.source_module())
                .or_default()
                .insert(cause);
        }
    }
    if *rule.indirect() {
        for (cause, ends) in &ends {
            let type_checking = *rule.include_type_checking();
            for source in
                shortest_import_chains(model.graph(), sources, ends, type_checking).into_keys()
            {
                open.entry(source).or_default().insert(*cause);
            }
        }
    }
    open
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
    imports: &[(&Import, Option<bool>)],
    chains: &BTreeMap<&str, Vec<&Import>>,
    open: &BTreeMap<&str, BTreeSet<Open>>,
) -> Vec<UnusedAllowance> {
    let used = |entry: &str| {
        unresolved(model, entry)
            || imports.iter().any(|(i, _)| i.source_module() == entry)
            || chains.contains_key(entry)
            || open.contains_key(entry)
    };
    let unused = rule
        .allowed_sources()
        .iter()
        .enumerate()
        .filter(|(_, entry)| !used(entry.as_text()));
    unused_entries("allowed_sources", unused).collect()
}

/// The shortest chain of imports from each source module that reaches the target side only through
/// other modules, for an `indirect` rule. A source module with a direct import of the target has its
/// direct judgement and no chain. The next hop is the smallest module name on a shortest path, and
/// the import of a hop is the one with the smallest id, so one run gives one chain (AD-1085).
pub(crate) fn forbidden_chains<'m>(
    model: &'m Model,
    rule: &ForbiddenDependency,
) -> BTreeMap<&'m str, Vec<&'m Import>> {
    let [sources, _] = dependency_sides(rule);
    let target = Target::forbidden(model, rule);
    let ends = (model.graph().imports().iter())
        .filter(|import| target.relation(import) == Relation::Inside)
        .map(Import::id)
        .collect();
    shortest_import_chains(model.graph(), sources, &ends, *rule.include_type_checking())
}

/// Whether any observation names or declares `symbol` on the selected target side.
pub(crate) fn target_symbol_observed(model: &Model, target: Target<'_>, symbol: &str) -> bool {
    let renamed = model.graph().renamed(symbol);
    let imported = model.graph().imports().iter().any(|import| {
        target.relation(import) == Relation::Inside
            && names_symbol(import, symbol, renamed) != Some(false)
    });
    imported || model.graph().declared(target.names(), symbol)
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
        .filter_map(|import| {
            let source = member(import.source_module())?;
            let target = member(import.target_module())?;
            let hidden = import.under_type_checking() && !rule.include_type_checking();
            (source != target && !hidden).then_some((import, source))
        })
        .collect()
}
