// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! What the top-level statements of a package body bind (`imports.rs`): the names that it binds
//! ahead of a submodule, whether it can give any name, the submodules that it imports, and the
//! module that a relative name of the package names.

use std::collections::{HashMap, HashSet};

use ruff_python_ast::{Stmt, StmtImportFrom};

use super::bound::{plain_from, Bound};
use crate::module::Module;

/// `_shadowed_names`: the names that a package body binds ahead of a submodule of the same name
/// (AD-53). Since AD-504 the names come from `bound.rs`: each statement of the module scope at any
/// depth, so `try: from . import _a as name` binds `name` too. `__getattr__` or a star import
/// empties the set. A plain `from . import name` binds the submodule itself and is no shadow.
pub(super) fn shadowing_names(module: &Module) -> HashSet<String> {
    shadowed(module, &Bound::of(&module.tree.body))
}

fn shadowed(module: &Module, bound: &Bound) -> HashSet<String> {
    if bound.getattr || bound.opaque {
        return HashSet::new();
    }
    let mut names = bound.names();
    for statement in &module.tree.body {
        let Stmt::ImportFrom(node) = statement else {
            continue;
        };
        if anchor(node, &module.name).as_deref() != Some(module.name.as_str()) {
            continue;
        }
        for (name, start) in plain_from(node) {
            if bound.only_at(name, start) {
                names.remove(name);
            }
        }
    }
    names
}

/// The submodules that a package body imports at its top level. The import system binds each
/// one as an attribute of the package, so `__getattr__` is not called for its name.
pub(super) fn own_submodules(module: &Module) -> HashSet<String> {
    let package = module.name.as_str();
    let mut found = HashSet::new();
    for statement in &module.tree.body {
        match statement {
            Stmt::ImportFrom(node) => {
                let Some(anchor) = anchor(node, package) else {
                    continue;
                };
                found.insert(anchor.clone());
                let names = node.names.iter().map(|alias| alias.name.as_str());
                found.extend(names.map(|name| format!("{anchor}.{name}")));
            }
            Stmt::Import(node) => {
                found.extend(node.names.iter().map(|alias| alias.name.to_string()));
            }
            _ => {}
        }
    }
    found
}

/// `importlib.util.resolve_name` for a name of `level` dots and then `name`. Each failure of it
/// on CPython 3.11 to 3.14 is an `ImportError`.
pub(super) fn resolve(level: u32, name: &str, package: &str) -> Option<String> {
    if package.is_empty() {
        return None;
    }
    let mut base = package;
    for _ in 1..level {
        base = &base[..base.rfind('.')?];
    }
    Some(if name.is_empty() {
        base.to_owned()
    } else {
        format!("{base}.{name}")
    })
}

/// The module that `from ... import` names, or `None` when `resolve_name` fails.
pub(super) fn anchor(node: &StmtImportFrom, package: &str) -> Option<String> {
    let name = node.module.as_ref().map_or("", |module| module.as_str());
    if node.level == 0 {
        return Some(name.to_owned());
    }
    resolve(node.level, name, package)
}

/// `collect_package_bindings`: for each package, the names that its body binds ahead of a
/// submodule. A later module of the same name replaces an earlier one, as in the Python dict.
pub(super) fn package_bindings(modules: &[Module]) -> HashMap<&str, HashSet<String>> {
    modules
        .iter()
        .filter(|module| module.is_init())
        .map(|module| (module.name.as_str(), shadowing_names(module)))
        .collect()
}

/// The package facts used to resolve imports and reads of module attributes.
#[derive(Default)]
pub(super) struct Lookup<'a> {
    pub(super) names: HashSet<&'a str>,
    directories: HashSet<&'a str>,
    bindings: HashMap<&'a str, HashSet<String>>,
    open: HashMap<&'a str, HashSet<String>>,
}

impl<'a> Lookup<'a> {
    pub(super) fn of(
        modules: &'a [Module],
        bounds: &[Bound],
        (names, directories): (HashSet<&'a str>, HashSet<&'a str>),
    ) -> Self {
        let packages = modules
            .iter()
            .zip(bounds)
            .filter(|(module, _)| module.is_init());
        let mut lookup = Self {
            names,
            directories,
            ..Self::default()
        };
        for (module, bound) in packages {
            lookup
                .bindings
                .insert(&module.name, shadowed(module, bound));
            if bound.getattr || bound.opaque {
                lookup.open.insert(&module.name, own_submodules(module));
            }
        }
        lookup
    }

    /// Resolve the written target and report whether the package can give a different value.
    pub(super) fn resolve(&self, anchor: &str, name: &str) -> (String, bool, bool) {
        let submodule = if anchor.is_empty() {
            name.to_owned()
        } else {
            format!("{anchor}.{name}")
        };
        let shadowed = self
            .bindings
            .get(anchor)
            .is_some_and(|names| names.contains(name));
        let exists = self.names.contains(submodule.as_str())
            || self.directories.contains(submodule.as_str());
        let open = self
            .open
            .get(anchor)
            .is_some_and(|own| !own.contains(&submodule));
        (submodule, !shadowed && exists, exists && (shadowed || open))
    }
}
