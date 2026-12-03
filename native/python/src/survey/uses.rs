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

use std::collections::{HashMap, HashSet};

use archkeel_facts::vocab::RouteWithheld;

use archkeel_facts::data::ImportData;
use archkeel_facts::{ImportFact, Record};
use ruff_python_ast::visitor::Visitor;

use super::binders::Binders;
use super::bound::Bound;
use super::uses_scan::{Origin, Scan, WrittenImport};
pub(crate) use visit::Escapes;
use visit::{Binding, Site, Uses, NAMESPACE};

#[path = "uses_visit.rs"]
mod visit;
use crate::module::Module;

/// Read each source against the same scanned import and package facts.
pub(super) fn escaped(
    (modules, binders, imports): Sources<'_>,
    (outside, outside_binders, outside_imports): Sources<'_>,
    bounds: &[Bound],
) -> (Escapes, Vec<Escapes>) {
    let scan = Scan {
        modules: modules.iter().map(|module| module.name.as_str()).collect(),
        bounds: modules
            .iter()
            .zip(bounds)
            .map(|(module, bound)| (module.name.as_str(), bound))
            .collect(),
        imports: origins(imports),
    };
    let mut found = Escapes::default();
    let inside_imports = by_source(imports);
    for (module, binders) in modules.iter().zip(binders) {
        read(
            module,
            binders,
            &scan,
            inside_imports.get(module.name.as_str()),
            &mut found,
        );
    }
    let outside_imports = by_source(outside_imports);
    let outside = outside
        .iter()
        .zip(outside_binders)
        .map(|(module, binders)| {
            let mut found = Escapes::default();
            read(
                module,
                binders,
                &scan,
                outside_imports.get(module.name.as_str()),
                &mut found,
            );
            found
        });
    (found, outside.collect())
}

type Sources<'a> = (&'a [Module], &'a [Binders], &'a [Record<ImportFact>]);

pub(super) fn unproved_imports(imports: &[Record<ImportFact>]) -> HashSet<&str> {
    imports
        .iter()
        .filter(|record| record.data.data().written_binding == Some(false))
        .map(|record| record.id.as_str())
        .collect()
}

fn origin<'a>(data: &'a ImportData, binding: &str) -> Origin<'a> {
    let (target, symbol) = (data.target_module.as_str(), data.symbol.as_deref());
    if symbol.is_none() && binding == super::binders::first_part(target) {
        (super::binders::first_part(target), symbol)
    } else {
        (target, symbol)
    }
}

fn origins(imports: &[Record<ImportFact>]) -> HashMap<(&str, &str), Vec<WrittenImport<'_>>> {
    let mut origins: HashMap<_, Vec<_>> = HashMap::new();
    for record in imports {
        let data = record.data.data();
        if let Some(binding) = data.binding.as_deref().filter(|name| *name != "*") {
            origins
                .entry((data.source_module.as_str(), binding))
                .or_default()
                .push((origin(data, binding), written_site(record)));
        }
    }
    origins
}

fn by_source(imports: &[Record<ImportFact>]) -> HashMap<&str, Vec<&Record<ImportFact>>> {
    let mut sources: HashMap<_, Vec<_>> = HashMap::new();
    for record in imports {
        sources
            .entry(record.data.data().source_module.as_str())
            .or_default()
            .push(record);
    }
    sources
}

fn read(
    module: &Module,
    binders: &Binders,
    scan: &Scan<'_>,
    imports: Option<&Vec<&Record<ImportFact>>>,
    found: &mut Escapes,
) {
    let mut bindings: HashMap<&str, Vec<Binding<'_>>> = HashMap::new();
    for record in imports.into_iter().flatten() {
        let data = record.data.data();
        let Some(binding) = data.binding.as_deref().filter(|name| *name != "*") else {
            continue;
        };
        let (target, symbol) = origin(data, binding);
        if let Some(id) = record
            .evidence_ids
            .first()
            .filter(|_| symbol.is_some_and(|name| NAMESPACE.contains(&name)))
        {
            found.record(
                &module.name,
                Site {
                    id: id.as_str().to_owned(),
                    span: None,
                    operation: None,
                },
                RouteWithheld::EscapedNamespace,
                scan.below(target),
            );
        }
        let site = written_site(record);
        let kind = match symbol {
            None => Binding::Module(target, site),
            Some(name) => Binding::Attribute(target, name, site),
        };
        bindings.entry(binding).or_default().push(kind);
    }
    Uses {
        module,
        scan,
        names: &bindings,
        binders,
        found,
        statement: None,
        local: HashMap::new(),
        in_class: false,
    }
    .visit_body(&module.tree.body);
}

fn written_site(record: &Record<ImportFact>) -> Option<&str> {
    (record.data.data().written_binding != Some(false)).then(|| record.id.as_str())
}

#[cfg(test)]
#[path = "uses_tests.rs"]
mod tests;
