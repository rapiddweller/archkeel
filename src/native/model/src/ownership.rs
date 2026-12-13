// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The owner of each module (slice S1).
//!
//! Reference engine: `ir/facts.py` `in_scope`, `ir/dependency.py` `module_in_ownership`, `ir/ownership.py`
//! `sole`, `ir/model.py` `ArchitectureContract.component_for` and `package_owners`, and
//! `check/evaluation/rules.py` `_modules_for_rule_source`. A module has an owner only when
//! exactly one component claims it: no claim and two claims (a nested package of two components,
//! or one module named twice) both leave it without an owner, so it stays visible to
//! `complete_assignment`.

use std::collections::{BTreeMap, HashMap};

use archkeel_contract::Component;

use crate::ids::{ComponentId, ModuleId, Table};
use crate::modules::Module;

/// True when `name` is `scope` or a dotted descendant of it (no partial segment).
pub fn in_scope(name: &str, scope: &str) -> bool {
    name.strip_prefix(scope)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

/// A single module or a whole dotted namespace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModuleSelection<'a> {
    /// Only this module.
    Exact(&'a str),
    /// This module and its descendants.
    Prefix(&'a str),
}

impl ModuleSelection<'_> {
    /// Does this selection include the module?
    pub fn matches(self, module: &str) -> bool {
        match self {
            Self::Exact(name) => module == name,
            Self::Prefix(prefix) => in_scope(module, prefix),
        }
    }
}

/// True when a component claims a module: one of its exact modules.
pub fn claims(component: &Component, module: &str) -> bool {
    component
        .exact_modules()
        .iter()
        .any(|exact| exact.as_text() == module)
}

/// The one claimant, or `None` for zero or many.
fn sole<T: Copy>(mut claims: impl Iterator<Item = T>) -> Option<T> {
    let first = claims.next()?;
    claims.next().is_none().then_some(first)
}

/// Index each uniquely claimed module name to its owning component.
/// Zero claims or two distinct claimants leave the module unowned.
pub(crate) fn owners_by_name(
    components: &Table<ComponentId, Component>,
) -> HashMap<String, ComponentId> {
    let mut seen: HashMap<&str, Option<ComponentId>> = HashMap::new();
    for (id, component) in components.iter() {
        for name in component.exact_modules().iter().map(|m| m.as_text()) {
            match seen.get_mut(name) {
                Some(slot) if *slot != Some(id) => *slot = None,
                Some(_) => {}
                None => {
                    seen.insert(name, Some(id));
                }
            }
        }
    }
    seen.into_iter()
        .filter_map(|(name, owner)| owner.map(|id| (name.to_owned(), id)))
        .collect()
}

/// The owner of each module of `held` that has exactly one owner. A mount reads only the
/// modules of its domain, so its table grows with the domain, not with the reply (AD-385).
pub(crate) fn owners<'m>(
    by_name: &HashMap<String, ComponentId>,
    held: impl Iterator<Item = (ModuleId, &'m Module)>,
) -> HashMap<ModuleId, ComponentId> {
    held.filter_map(|(id, module)| by_name.get(module.name()).copied().map(|owner| (id, owner)))
        .collect()
}

/// The one component in `components` that claims a module name, or `None` when zero or many claim it.
pub(crate) fn owner_of_table(
    components: &Table<ComponentId, Component>,
    module: &str,
) -> Option<ComponentId> {
    sole(
        components
            .iter()
            .filter(|(_, component)| claims(component, module))
            .map(|(id, _)| id),
    )
}

/// True when `file` lies below `dir` (`""` is the repository root).
fn below(file: &str, dir: &str) -> bool {
    !file.is_empty()
        && (dir.is_empty()
            || file
                .strip_prefix(dir)
                .is_some_and(|rest| rest.starts_with('/')))
}

/// Directory ownership (slice S5a, O4: crate level). A component with a directory and no claim of its
/// own owns the modules whose file lies below its directory and below no deeper component directory.
/// Its claim lists exactly those modules, never a prefix: a prefix would also claim a module of another
/// directory, or a module with no file. A component with a claim keeps it. A module with no file, or
/// below no component directory, has no directory owner and stays visible to `complete_assignment`.
pub(crate) fn with_directory_claims<'m>(
    components: Table<ComponentId, Component>,
    modules: impl Iterator<Item = &'m Module>,
) -> Result<Table<ComponentId, Component>, String> {
    let rows: Vec<Component> = components.iter().map(|(_, row)| row.clone()).collect();
    let directories: Vec<(usize, &str)> = rows
        .iter()
        .enumerate()
        .filter_map(|(at, row)| row.path().as_deref().map(|dir| (at, dir)))
        .collect();
    // A directory is the boundary of one component. A tie is never resolved by order: it is refused.
    let mut seen = std::collections::BTreeSet::new();
    if let Some((_, dir)) = directories.iter().find(|(_, dir)| !seen.insert(*dir)) {
        return Err((*dir).to_owned());
    }
    let claimless = |row: &Component| row.path().is_some() && row.exact_modules().is_empty();
    // A module with no file, or below no component directory, has no directory owner: it stays
    // visible to `complete_assignment`. A deeper component with its own claim keeps the modules
    // below its directory out of the parent's claim; its claim decides which of them it owns.
    let mut held: BTreeMap<usize, Vec<&str>> = BTreeMap::new();
    for module in modules {
        let deepest = directories
            .iter()
            .filter(|(_, dir)| below(module.file(), dir))
            .max_by_key(|(_, dir)| dir.len());
        if let Some((at, _)) = deepest.filter(|(at, _)| claimless(&rows[*at])) {
            held.entry(*at).or_default().push(module.name());
        }
    }
    let claimed: Vec<Component> = rows
        .iter()
        .enumerate()
        .map(|(at, row)| match held.get(&at) {
            Some(names) => row.claiming(
                &names
                    .iter()
                    .map(|name| (*name).to_owned())
                    .collect::<Vec<_>>(),
            ),
            None => row.clone(),
        })
        .collect();
    Ok(Table::of_rows(claimed).unwrap_or(components))
}

#[cfg(test)]
#[path = "ownership_tests.rs"]
mod tests;
