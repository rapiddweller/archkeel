// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The modules of the scan that the use visitor reads, and the written re-exports between them
//! (AD-504). A re-export is a plain `import` statement that binds a name once.

use std::collections::{HashMap, HashSet};

use super::bound::Bound;
use super::bound_kind::Kind;

use super::uses::proof::{Origin, Unproven};

/// The facts that the visitor reads about the scan.
pub(super) struct Scan<'m> {
    pub(super) writes: &'m super::class_writes::ClassWrites,
    pub(super) exposed_receivers: HashSet<(&'m str, &'m str)>,
    pub(super) complete: bool,
    pub(super) classes: HashMap<(&'m str, &'m str), &'m ruff_python_ast::StmtClassDef>,
    pub(super) children: HashMap<(&'m str, &'m str), Vec<(&'m str, &'m str)>>,
    pub(super) modules: HashSet<&'m str>,
    pub(super) bounds: HashMap<&'m str, &'m Bound>,
    /// The imports of each module by bound name: (target module, symbol).
    pub(super) imports: HashMap<(&'m str, &'m str), Vec<Origin<'m>>>,
    /// The classes whose own state the scan does not prove.
    pub(super) unproven: Unproven,
}

impl Scan<'_> {
    pub(super) fn written_import(&self, module: &str, name: &str) -> Option<Origin<'_>> {
        let bound = self.bounds.get(module).filter(|bound| !bound.getattr)?;
        if bound.kind(name) != Some(Kind::Import) {
            return None;
        }
        let [import] = self.imports.get(&(module, name))?.as_slice() else {
            return None;
        };
        Some(*import)
    }

    /// The module that a written `from module import name` binds: the submodule of that name, or
    /// the module that the one plain import of `name` in `module` binds, through the written
    /// chain of re-exports. It is no guess about a value: the chain is the import statements.
    pub(super) fn module_value(&self, module: &str, name: &str, depth: usize) -> Option<String> {
        let submodule = format!("{module}.{name}");
        if self.modules.contains(submodule.as_str()) {
            return Some(submodule);
        }
        if depth >= 8 {
            return None;
        }
        let (target, symbol) = self.written_import(module, name)?;
        match symbol {
            Some(symbol) => self.module_value(target, symbol, depth + 1),
            None if self.modules.contains(target) => Some(target.to_owned()),
            None => None,
        }
    }

    /// The module and each module below it.
    pub(super) fn below(&self, module: &str) -> Vec<String> {
        let child = format!("{module}.");
        let names = self.modules.iter().copied();
        names
            .filter(|name| *name == module || name.starts_with(&child))
            .map(str::to_owned)
            .collect()
    }
}
