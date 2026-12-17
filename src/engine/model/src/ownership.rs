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

/// Repository paths from the file up to the root, independent of the host OS.
pub(crate) fn ancestors(file: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(file), |path| {
        (!path.is_empty()).then(|| path.rsplit_once('/').map_or("", |(dir, _)| dir))
    })
}

/// The nearest claim or directory boundary decides ownership. Only collected files
/// supply exact module names.
pub(crate) fn with_directory_claims<'m>(
    components: Table<ComponentId, Component>,
    modules: impl Iterator<Item = &'m Module>,
) -> Result<Table<ComponentId, Component>, String> {
    let rows: Vec<Component> = components.iter().map(|(_, row)| row.clone()).collect();
    let mut explicit = HashMap::new();
    let mut directories = HashMap::new();
    for (at, row) in rows.iter().enumerate() {
        if let Some(dir) = row.path().as_deref() {
            // A restricted node still stops its parent from taking unlisted siblings.
            let implicit = row.owns().is_none() && row.exact_modules().is_empty();
            if directories.insert(dir, implicit.then_some(at)).is_some() {
                return Err(dir.to_owned());
            }
        }
        for path in row.owns().iter().flatten() {
            if explicit.insert(path.as_str(), at).is_some() {
                return Err(path.to_owned());
            }
        }
    }
    let mut held: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    for module in modules.filter(|module| !module.file().is_empty()) {
        // Keep Some(None) until the walk stops: a restricted directory has no default owner.
        let owner = ancestors(module.file()).find_map(|path| {
            if let Some(&at) = explicit.get(path) {
                return Some(Some(at));
            }
            if path == module.file() {
                return None;
            }
            directories.get(path).copied()
        });
        if let Some(at) = owner.flatten() {
            held.entry(at).or_default().push(module.name().to_owned());
        }
    }
    let claimed: Vec<Component> = rows
        .iter()
        .enumerate()
        .map(|(at, row)| match held.get(&at) {
            Some(names) => row.claiming(names),
            None => row.clone(),
        })
        .collect();
    Ok(Table::of_rows(claimed).unwrap_or(components))
}

#[cfg(test)]
#[path = "../tests/unit/ownership_tests.rs"]
mod tests;
