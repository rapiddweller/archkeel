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
pub(super) use super::hazards_names::{DYNAMIC, IMPORT_SYSTEM, RESOURCE_ANCHOR};
use super::literal::Proof;
use walk::Walk;

pub(super) use bind::exposed;
pub(super) use comprehension::trojans as comprehension_trojans;
pub(super) use reexport::{table, Reexports};
pub(super) use trojan_horse::Site;

#[path = "hazards_annotation.rs"]
mod annotation;
#[path = "hazards_bind.rs"]
mod bind;
#[path = "hazards_comprehension.rs"]
mod comprehension;
pub(super) use comprehension::parts as comprehension_parts;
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
pub(super) fn sites(source: &str, minor: u32, use_loader_proof: bool) -> Vec<Site> {
    let module = crate::test_module(source, minor);
    let tree = &module.tree;
    let body = Bound::of(&tree.body);
    let binders = Binders::of(tree);
    let mut imports = super::imports::collect_for_hazard_tests((
        std::slice::from_ref(&module),
        &[binders],
        std::slice::from_ref(&body),
    ))
    .pop()
    .expect("one module");
    reflect::aliases(tree, &mut imports.origins);
    let proof = if use_loader_proof {
        imports.proof
    } else {
        Proof::default()
    };
    sites_with_bindings(tree, proof, &Reexports::new(), (&imports.origins, &body))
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
#[path = "../../tests/unit/survey/hazards_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../../tests/unit/survey/hazards_inert_tests.rs"]
mod inert_tests;

#[cfg(test)]
#[path = "../../tests/unit/survey/hazards_import_read_tests.rs"]
mod import_read_tests;

#[cfg(test)]
#[path = "../../tests/unit/survey/hazards_sys_witness_tests.rs"]
mod sys_witness_tests;

#[cfg(test)]
#[path = "../../tests/unit/survey/hazards_anchor_tests.rs"]
mod anchor_tests;

#[cfg(test)]
#[path = "../../tests/unit/survey/hazards_key_read_tests.rs"]
mod key_read_tests;
