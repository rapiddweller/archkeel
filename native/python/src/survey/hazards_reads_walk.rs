// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The walk of a module applies the typed reads of `hazards_reads.rs` (#2231, AD-1540). This file only
//! adds methods to `Walk`; nothing refers to it by path.

use ruff_python_ast::{Expr, ExprCall};

use super::reads::{literal_read, Read};

/// The names that a `from` import or an alias binds for a typed read: the two callables, and the
/// module `importlib.metadata`, whose inert reads are no site (`hazards_inert.rs`).
const BOUND: [&str; 3] = [
    "importlib.resources.files",
    "importlib.util.find_spec",
    "importlib.metadata",
];

impl super::Walk<'_> {
    /// A typed read (`literal_read`) is its edge, or nothing: true when `call` is one.
    pub(super) fn typed_read(&mut self, expr: &Expr, call: &ExprCall) -> bool {
        let trusted = |id: &str| self.typed.trusts(id);
        match literal_read(call, &|id| self.origins(id), &trusted) {
            Some(Read::Edge(target)) => {
                self.push(super::LITERAL, &target, expr);
                if let Some(kind) = super::module_hazard(&target) {
                    self.push(kind, &target, expr);
                }
                true
            }
            Some(Read::Nothing) => true,
            None => false,
        }
    }

    /// Mark the import statements that a typed read makes redundant (AD-1540). `import importlib.sub`
    /// binds `importlib`, and each use of the name is read; a `from importlib.resources import files`
    /// (or `find_spec`, or the module `importlib.metadata`) binds a name whose other uses are each a
    /// site of the same name, so a name with no other site has only typed reads. Such a statement is
    /// no site when no other module takes its binding (`taken::dropped`, decided by the survey): a
    /// module that takes the binding reads it as a plain name that no walk of its own knows as a
    /// hazard, so the statement stays its site then.
    pub(super) fn mark_typed_imports(&mut self) {
        for qualified in BOUND {
            let count = self.found.iter().filter(|s| s.detail == qualified).count();
            for site in self.found.iter_mut().filter(|s| s.detail == qualified) {
                let own = site
                    .binding
                    .as_ref()
                    .is_some_and(|n| self.typed.unique.contains(n));
                site.typed = count == 1 && own;
            }
        }
        for site in &mut self.found {
            let module = site.detail.starts_with("importlib.")
                && site.binding.as_deref() == Some("importlib");
            site.typed |= module && self.typed.plain && site.kind == super::DYNAMIC;
        }
    }
}
