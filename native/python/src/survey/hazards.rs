// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The sites that can import a module that no `import` statement names (AD-450).
//! - A dynamic import is a reference to a trojan horse, builtin or import function, or a computed
//!   attribute name on an unproved receiver (#1967).
//! - An import-system change is a reference to `STATE` or a write to a package `__path__`.
//! - A module above a hazard name used as a value is a dynamic import too.

use ruff_python_ast::visitor::Visitor;
use ruff_python_ast::ModModule;

#[cfg(test)]
use super::binders::Binders;
use super::bound::Bound;
pub(super) use super::hazards_names::{DYNAMIC, IMPORT_SYSTEM, LITERAL};
use super::literal::Proof;
use walk::Walk;

pub(super) use bind::{bindings, exposed};
pub(super) use comprehension::trojans as comprehension_trojans;
pub(super) use reexport::{table, Reexports};
pub(super) use trojan_horse::Site;

pub(super) const BUILTINS: [&str; 12] = [
    "isinstance",
    "globals",
    "getattr",
    "setattr",
    "delattr",
    "vars",
    "set",
    "sorted",
    "list",
    "tuple",
    "frozenset",
    "len",
];

#[path = "hazards_annotation.rs"]
mod annotation;
#[path = "hazards_bind.rs"]
mod bind;
#[path = "hazards_comprehension.rs"]
mod comprehension;
#[path = "hazards_namespace.rs"]
mod namespace;
/// The class of the names that an `eval` or `exec` call hands to its code (#2239), for `class_writes`.
pub(super) use namespace::of as namespace_of;
#[path = "hazards_reexport.rs"]
mod reexport;
#[path = "hazards_reflect.rs"]
pub(super) mod reflect;
#[path = "hazards_trojan_horse.rs"]
mod trojan_horse;
#[path = "hazards_walk.rs"]
mod walk;

/// The sites of a module, in source order.
#[cfg(test)]
pub(super) fn sites(
    tree: &ModModule,
    proof: Proof,
    _binders: &Binders,
    reexports: &Reexports,
) -> Vec<Site> {
    sites_with_bindings(
        tree,
        proof,
        reexports,
        (&bindings(tree, ""), &Bound::of(&tree.body)),
    )
}

/// Reuse the import bindings that feed the re-export table.
pub(super) fn sites_with_bindings(
    tree: &ModModule,
    proof: Proof,
    reexports: &Reexports,
    (bound, module_bindings): (&std::collections::HashMap<String, Vec<String>>, &Bound),
) -> Vec<Site> {
    let mut walk = Walk::new(tree, proof, reexports, bound, module_bindings);
    for stmt in &tree.body {
        walk.visit_stmt(stmt);
    }
    walk.found
}

#[cfg(test)]
#[path = "hazards_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "hazards_inert_tests.rs"]
mod inert_tests;
