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

use std::collections::HashMap;

use archkeel_contract::Component;

use crate::ids::{ComponentId, ModuleId, Table};
use crate::modules::Module;

/// True when `name` is `scope` or a dotted descendant of it (no partial segment).
pub fn in_scope(name: &str, scope: &str) -> bool {
    name.strip_prefix(scope)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

/// True when a component claims a module: one of its exact modules, or below one of its packages.
pub fn claims(component: &Component, module: &str) -> bool {
    component
        .exact_modules()
        .iter()
        .any(|exact| exact.as_text() == module)
        || component
            .packages()
            .iter()
            .any(|package| in_scope(module, package.as_text()))
}

/// The one claimant, or `None` for zero or many.
fn sole<T: Copy>(mut claims: impl Iterator<Item = T>) -> Option<T> {
    let first = claims.next()?;
    claims.next().is_none().then_some(first)
}

/// The owner of each module of `held` that has exactly one owner. A mount reads only the
/// modules of its domain, so its table grows with the domain, not with the reply (AD-385).
pub(crate) fn owners<'m>(
    components: &Table<ComponentId, Component>,
    held: impl Iterator<Item = (ModuleId, &'m Module)>,
) -> HashMap<ModuleId, ComponentId> {
    held.filter_map(|(id, module)| owner_of(components, module.name()).map(|owner| (id, owner)))
        .collect()
}

/// The one component that claims a module name, or `None` when zero or many claim it.
pub fn owner_of(components: &Table<ComponentId, Component>, module: &str) -> Option<ComponentId> {
    sole(
        components
            .iter()
            .filter(|(_, component)| claims(component, module))
            .map(|(id, _)| id),
    )
}
