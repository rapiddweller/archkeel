// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The written binding and publication route of each import that names a symbol (AD-504; `ir/reexports.py`,
//! `resolve_reexports`): the names that the symbol passes through when a module re-exports it.
//!
//! The written binding answers the door. A complete route serves readers that need the origin.
//! The forms that withhold a route:
//!
//! - a hop whose binding is not unique in its module, a cycle, or an alias
//!   with two targets (4.0.1 `reexport_candidate`);
//! - a hop in a module whose `__all__` is not one literal list of strings (dynamic, augmented,
//!   imported or only read), because the names that the module publishes are unknown;
//! - a binding that is not the one plain statement of its module (`bound.rs`): an import in a
//!   function, a class body or a compound statement binds no module name, or another statement
//!   binds the name too;
//! - a package name that may be the attribute or the submodule (`from pkg import name` where
//!   the package body binds `name` in any form), and a guarded import that passes a re-export.
//!
use std::collections::{BTreeSet, HashMap, HashSet};

use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::{RouteWithheld, Visibility};
use archkeel_facts::{ImportFact, Record};

use super::binders::Binders;
use super::bound::Bound;
use crate::module::Module;

type Aliases = HashMap<String, BTreeSet<String>>;

/// One import that re-exports a binding of its module: the aliased name, its target, and whether
/// the survey proved the pair before the walk (`reexport_candidate`, unique bindings).
struct Link {
    binding: String,
    target: String,
    proven: bool,
}

/// Resolve the written entry without following the definition behind a re-export.
pub(super) fn written(
    imports: &mut [Record<ImportFact>],
    (modules, binders, bounds): (&[Module], &[Binders], &[Bound]),
    overload_writes: &HashSet<String>,
) {
    let local_typing = modules
        .iter()
        .any(|module| module.name.as_str() == "typing");
    let bounds: HashMap<_, _> = modules
        .iter()
        .zip(binders)
        .zip(bounds)
        .map(|((module, binders), bound)| {
            let mut overloads = bound.overloads(&module.tree.body);
            if local_typing || overload_writes.contains(&module.name) {
                // Removing a declaration would let the ordinary binder prove a lone stub.
                overloads.values_mut().for_each(|proven| *proven = false);
            }
            (module.name.as_str(), (bound, binders, overloads))
        })
        .collect();
    for record in imports {
        if !matches!(record.payload(), ImportFact::Import(_)) {
            continue;
        }
        let data = record.import_mut();
        let Some((bound, binders, overloads)) = bounds.get(data.target_module.as_str()) else {
            continue;
        };
        data.written_binding = Some(
            data.written_binding != Some(false)
                && data.symbol.as_deref().is_none_or(|name| {
                    overloads
                        .get(name)
                        .copied()
                        .unwrap_or_else(|| bound.kind(name).is_some())
                }),
        );
        if let Some(name) = data.symbol.as_deref().filter(|name| *name != "*") {
            // An alias can bind a private entry without a declaration at the facade (AD-2210).
            let private = name.starts_with('_');
            data.symbol_visibility = Nullable::Value(if private {
                Visibility::Private
            } else {
                Visibility::PublicName
            });
            data.written_exposure = if binders.all_unread {
                None
            } else if binders.all_literal {
                Some(binders.all_exports.contains(name))
            } else {
                Some(!private)
            };
        }
    }
}

/// Write the route of each import that names a symbol.
pub(crate) fn resolve(
    imports: &mut [Record<ImportFact>],
    unread_all: &HashSet<String>,
    (sole, ambiguous): (&HashSet<String>, &HashSet<String>),
) {
    let links: Vec<_> = imports.iter().map(|record| link(record, sole)).collect();
    let mut aliases = Aliases::new();
    let mut uncertain = HashSet::new();
    let mut other_imports = HashSet::new();
    for (record, item) in imports.iter().zip(&links) {
        let Some(item) = item else { continue };
        // A nested import can withhold the origin route, but only the actual
        // module binder can invalidate an independently proven written name.
        if !sole.contains(record.fact_id().as_str()) {
            other_imports.insert(item.binding.as_str());
            continue;
        }
        aliases
            .entry(item.binding.clone())
            .or_default()
            .insert(item.target.clone());
        if !item.proven {
            uncertain.insert(item.binding.clone());
        }
    }
    let mut reexports: HashMap<String, String> = HashMap::new();
    for (record, item) in imports.iter().zip(&links) {
        let data = record.payload().data();
        let Some(item) = item.as_ref().filter(|item| item.proven) else {
            continue;
        };
        if !proven_route(&item.binding, &aliases, &uncertain) {
            uncertain.insert(item.binding.clone());
        } else if data.reexport {
            reexports.insert(item.binding.clone(), item.target.clone());
        }
    }
    for record in imports.iter_mut() {
        let skipped = record.payload().data().written_binding == Some(false)
            && ambiguous.contains(record.fact_id().as_str());
        let data = record.import_mut();
        let Some(symbol) = data.symbol.as_deref().filter(|symbol| *symbol != "*") else {
            continue;
        };
        let chain = route(
            &format!("{}.{symbol}", data.target_module.as_str()),
            &reexports,
        );
        // The first cause that withholds the route; the reply states it with the empty chain.
        let guarded = data.under_type_checking && chain.len() > 1;
        let cause = if skipped {
            Some((RouteWithheld::AmbiguousReexport, None))
        } else if let Some(hop) = chain
            .iter()
            .find(|hop| uncertain.contains(*hop) || other_imports.contains(hop.as_str()))
        {
            // A sole import in a facade cannot establish a name that its source does
            // not bind. Keep the written site and the reason for the missing proof.
            if data.written_binding == Some(true) && uncertain.contains(hop) {
                data.written_binding = Some(false);
            }
            Some((RouteWithheld::UncertainHop, Some(hop.clone())))
        } else if let Some(module) = chain
            .iter()
            .filter_map(|hop| hop.rsplit_once('.').map(|(module, _)| module))
            .find(|module| unread_all.contains(*module))
        {
            Some((RouteWithheld::UnreadableExportList, Some(module.to_owned())))
        } else {
            // A route under `TYPE_CHECKING` that passes a re-export is not proven for the model,
            // which reads the first hop of a guarded import only (the TypeScript type rule).
            guarded.then_some((RouteWithheld::TypeOnlyReexport, None))
        };
        data.route_withheld_hops = cause.is_some().then(|| chain.clone());
        data.reexport_chain = Some(if cause.is_some() { Vec::new() } else { chain });
        (data.route_withheld, data.route_withheld_at) = match cause {
            Some((cause, at)) => (Some(cause), at),
            None => (None, None),
        };
    }
}

/// The re-export that one import states, when it states one with a binding and a symbol.
fn link(record: &Record<ImportFact>, sole: &HashSet<String>) -> Option<Link> {
    let data = record.payload().data();
    let (symbol, binding) = (data.symbol.as_deref()?, data.binding.as_deref()?);
    let candidate = data.reexport_candidate == Some(true);
    // Implicit module aliases propagate uncertainty. Only explicit re-exports
    // add public hops to the route.
    if symbol.is_empty() || !(data.reexport || candidate || data.module_level_import) {
        return None;
    }
    let (source, target) = (data.source_module.as_str(), data.target_module.as_str());
    Some(Link {
        binding: format!("{source}.{binding}"),
        target: format!("{target}.{symbol}"),
        proven: !candidate
            && sole.contains(record.fact_id().as_str())
            && data.written_binding != Some(false),
    })
}

/// `_reexport_route_is_proven`: each alias on the way has one target, no cycle, and is certain.
fn proven_route(binding: &str, aliases: &Aliases, uncertain: &HashSet<String>) -> bool {
    let mut visited = HashSet::new();
    let mut current = binding;
    while let Some(targets) = aliases.get(current) {
        if !visited.insert(current) || uncertain.contains(current) || targets.len() != 1 {
            return false;
        }
        match targets.iter().next() {
            Some(next) => current = next,
            None => return false,
        }
    }
    true
}

/// The hops of one route: the imported name, then each proven re-export (`_record_import_origins`).
fn route(first: &str, reexports: &HashMap<String, String>) -> Vec<String> {
    let mut chain = vec![first.to_owned()];
    let mut seen: HashSet<&str> = HashSet::from([first]);
    let mut current = first;
    while let Some(next) = reexports
        .get(current)
        .filter(|next| !seen.contains(next.as_str()))
    {
        seen.insert(next);
        chain.push(next.clone());
        current = next;
    }
    chain
}

#[cfg(test)]
#[path = "../../tests/unit/survey/routes_tests.rs"]
mod tests;
