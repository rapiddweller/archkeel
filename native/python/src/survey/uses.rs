// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The modules of the scan whose namespace may change under a route (AD-504): one visitor of the
//! uses of a module binding, with a closed list of harmless uses.
//!
//! A route through a module is proven only for the namespace that the module's own statements
//! build. A name that an import binds to a module of the scan *escapes* in each use but one: a direct attribute load `name.attr`, and a call
//! `name.attr(...)`, when `attr` is no namespace (`__dict__`, `__all__`, `__setattr__`,
//! `__delattr__`) and no child module. Each other use is an escape, so the visitor fails closed:
//! an attribute store, `+=`, `del`, a call that passes the name (`setattr`, `getattr`, `vars`,
//! `patch(lib)`), an assignment of the bare name, a container, a conditional, a return, a
//! comprehension target, and an import of `__dict__` or `__all__` from the module. An escaped
//! module and each module below it remain open to runtime changes.
//!
//! The walk does not guess what an imported name may denote (AD-2260 rules 6 and 10). A name that
//! the import statement does not write as a module of the scan is a value, and its use is no escape.
//! A write through `sys.modules`, a computed import, `globals()` of another module, a writer
//! outside the scan roots and a C extension are not seen here: the first two are survey gaps
//! (AD-450); the rest is listed in `docs/known-limits.md`.

use std::collections::HashMap;

use archkeel_facts::vocab::RouteWithheld;

use archkeel_facts::{ImportFact, Record};
use ruff_python_ast::visitor::Visitor;

use super::bound::Bound;
use super::uses_scan::Scan;
pub(crate) use visit::Escapes;
use visit::{Binding, Site, Uses, NAMESPACE};

#[path = "uses_visit.rs"]
mod visit;
use crate::module::Module;

/// The modules that a use of a module binding in `modules` can change.
pub(super) fn escaped(modules: &[Module], imports: &[Record<ImportFact>]) -> Escapes {
    let mut scan = Scan {
        modules: modules.iter().map(|module| module.name.as_str()).collect(),
        bounds: modules
            .iter()
            .map(|module| (module.name.as_str(), Bound::of(&module.tree.body)))
            .collect(),
        imports: HashMap::new(),
    };
    let mut bindings: HashMap<&str, HashMap<&str, Vec<Binding>>> = HashMap::new();
    let mut found = Escapes::default();
    for record in imports {
        let data = record.data.data();
        let source = data.source_module.as_str();
        let Some(binding) = data.binding.as_deref().filter(|name| *name != "*") else {
            continue;
        };
        let (target, symbol) = (data.target_module.as_str(), data.symbol.as_deref());
        let bound_target =
            if symbol.is_none() && binding == target.split('.').next().unwrap_or(target) {
                binding
            } else {
                target
            };
        scan.imports
            .entry((source, binding))
            .or_default()
            .push((bound_target, symbol));
        if let Some(id) = record
            .evidence_ids
            .first()
            .filter(|_| symbol.is_some_and(|name| NAMESPACE.contains(&name)))
        {
            found.record(
                source,
                Site {
                    id: id.as_str().to_owned(),
                    span: None,
                    writer_statement: None,
                },
                RouteWithheld::EscapedNamespace,
                scan.below(target),
            );
        }
        let kind = match symbol {
            None => Binding::Module(bound_target.to_owned()),
            Some(name) => Binding::Attribute(target.to_owned(), name.to_owned()),
        };
        bindings
            .entry(source)
            .or_default()
            .entry(binding)
            .or_default()
            .push(kind);
    }
    for module in modules {
        let mut walk = Uses {
            module,
            scan: &scan,
            names: bindings.get(module.name.as_str()),
            found: &mut found,
            statement: None,
        };
        walk.visit_body(&module.tree.body);
    }
    found
}

#[cfg(test)]
#[path = "uses_tests.rs"]
mod tests;
