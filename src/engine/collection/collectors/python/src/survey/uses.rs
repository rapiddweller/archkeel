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
//! The walk does not guess a receiver's runtime value (AD-2260 rules 6 and 10). A write to an
//! unbounded value is a window at the write, without a claim about the affected module.
//! A write through `sys.modules`, a computed import, `globals()` of another module, a writer
//! outside the scan roots and a C extension are not seen here: the first two are survey gaps
//! (AD-450); the rest is listed in `docs/known-limits.md`.

use std::collections::HashMap;

use archkeel_facts::vocab::RouteWithheld;

use archkeel_facts::{ImportFact, Record};
use ruff_python_ast::visitor::Visitor;
use ruff_text_size::Ranged;

use super::binders::Binders;
use super::bound::Bound;
use super::class_writes::ClassWrites;
use super::imports::Collected;
use super::module_scopes::{Kind, Scope};
use proof::Origin;
use scan::Scan;
pub(crate) use state::Escapes;
use state::{Site, Uses, NAMESPACE};

#[path = "uses_own_state.rs"]
mod own_state;
#[path = "uses_proof.rs"]
pub(super) mod proof;
#[path = "uses_scan.rs"]
mod scan;
#[path = "uses_state.rs"]
mod state;
#[path = "uses_visit.rs"]
mod visit;
use crate::module::Module;

/// Read each source against the same scanned import and package facts.
pub(super) fn escaped(
    (modules, binders, imports): Sources<'_>,
    (outside, outside_binders, outside_imports): Sources<'_>,
    bounds: &[Bound],
    lookup: &super::package_body::Lookup<'_>,
    complete: bool,
) -> (Escapes, Vec<Escapes>) {
    let mut import_origins = origins(imports);
    let stars = (imports.records.iter().chain(&outside_imports.records))
        .filter(|record| record.payload().data().binding.as_deref() == Some("*"))
        .map(|record| record.payload().data().target_module.as_str().to_owned())
        .collect();
    // An outside importer has no checked binding in the proof table.
    let module_routes = [imports, outside_imports]
        .into_iter()
        .flat_map(|source| {
            source
                .records
                .iter()
                .filter(|record| record.payload().data().symbol.is_none())
                .flat_map(|record| source.bound_modules(record))
        })
        .chain(
            outside_imports
                .records
                .iter()
                .map(|record| record.payload().data().target_module.as_str()),
        )
        .collect();
    let unproven = proof::unproven(
        modules
            .iter()
            .zip(binders)
            .chain(outside.iter().zip(outside_binders)),
        &import_origins,
        complete,
        &module_routes,
        &stars,
    );
    // A loader call is not a written import statement for the constructor proof.
    add_loaded_origins(&mut import_origins, modules, bounds, imports);
    let scan = Scan {
        unproven,
        lookup,
        imports: import_origins,
    };
    let mut found = Escapes::default();
    let inside_imports = by_source(&imports.records);
    for ((module, binders), written) in modules.iter().zip(binders).zip(&imports.written) {
        read(
            module,
            binders,
            &scan,
            inside_imports.get(module.name.as_str()),
            imports,
            &written.loads,
            &mut found,
        );
    }
    let sources = by_source(&outside_imports.records);
    let outside = outside
        .iter()
        .zip(outside_binders)
        .zip(&outside_imports.written)
        .map(|((module, binders), written)| {
            let mut found = Escapes::default();
            read(
                module,
                binders,
                &scan,
                sources.get(module.name.as_str()),
                outside_imports,
                &written.loads,
                &mut found,
            );
            found
        });
    (found, outside.collect())
}

type Sources<'a> = (&'a [Module], &'a [Binders], &'a Collected);

fn add_loaded_origins<'a>(
    origins: &mut HashMap<(&'a str, &'a str), Vec<Origin<'a>>>,
    modules: &'a [Module],
    bounds: &[Bound],
    imports: &'a Collected,
) {
    for ((module, bound), written) in modules.iter().zip(bounds).zip(&imports.written) {
        if written.loads.is_empty() {
            continue;
        }
        for stmt in &module.tree.body {
            let Some((targets, Some(value))) = super::value::assignment_parts(stmt) else {
                continue;
            };
            let Some(target) = written.loads.get(&value.range()) else {
                continue;
            };
            let names = targets.into_iter().filter_map(crate::module::plain_name);
            for name in names.filter(|name| bound.sole(name, stmt.range().start())) {
                origins
                    .entry((&module.name, name))
                    .or_default()
                    .push(Origin {
                        target,
                        symbol: None,
                        sole: true,
                    });
            }
        }
    }
}

fn origins_of<'a>(
    imports: &'a Collected,
    record: &'a Record<ImportFact>,
) -> impl Iterator<Item = Origin<'a>> {
    let data = record.payload().data();
    let sole = imports.sole.contains(record.fact_id().as_str());
    imports.bound_modules(record).map(move |target| Origin {
        target,
        symbol: data.symbol.as_deref(),
        sole,
    })
}

fn origins(imports: &Collected) -> HashMap<(&str, &str), Vec<Origin<'_>>> {
    let mut origins: HashMap<_, Vec<_>> = HashMap::new();
    for record in &imports.records {
        let data = record.payload().data();
        if let Some(binding) = data.binding.as_deref().filter(|name| *name != "*") {
            origins
                .entry((data.source_module.as_str(), binding))
                .or_default()
                .extend(origins_of(imports, record));
        }
    }
    origins
}

fn by_source(imports: &[Record<ImportFact>]) -> HashMap<&str, Vec<&Record<ImportFact>>> {
    let mut sources: HashMap<_, Vec<_>> = HashMap::new();
    for record in imports {
        sources
            .entry(record.payload().data().source_module.as_str())
            .or_default()
            .push(record);
    }
    sources
}

fn read(
    module: &Module,
    binders: &Binders,
    scan: &Scan<'_>,
    source: Option<&Vec<&Record<ImportFact>>>,
    imports: &Collected,
    loads: &HashMap<ruff_text_size::TextRange, String>,
    found: &mut Escapes,
) {
    let mut bindings: HashMap<&str, Vec<Origin<'_>>> = HashMap::new();
    for record in source.into_iter().flatten() {
        let data = record.payload().data();
        let Some(binding) = data.binding.as_deref().filter(|name| *name != "*") else {
            continue;
        };
        let target = data.target_module.as_str();
        let symbol = data.symbol.as_deref();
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
                    own_state_reason: None,
                },
                RouteWithheld::EscapedNamespace,
                scan.below(target),
            );
        }
        bindings
            .entry(binding)
            .or_default()
            .extend(origins_of(imports, record));
    }
    Uses {
        module,
        scan,
        names: &bindings,
        loads,
        binders,
        found,
        statement: None,
        item: Default::default(),
        digests: Default::default(),
        local: HashMap::new(),
        in_class: false,
        scopes: vec![Scope::of(Kind::Module, &module.tree.body, None)],
        assignment_target: None,
        bounded_classes: Default::default(),
        constructible_classes: Default::default(),
        class_writes: {
            let mut writes = ClassWrites::default();
            writes.add(&module.tree);
            writes
        },
    }
    .visit_body(&module.tree.body);
}

#[cfg(test)]
#[path = "../../tests/unit/survey/uses_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../../tests/unit/survey/uses_scope_tests.rs"]
mod scope_tests;

#[cfg(test)]
#[path = "../../tests/unit/survey/uses_scope_state_tests.rs"]
mod scope_state_tests;
