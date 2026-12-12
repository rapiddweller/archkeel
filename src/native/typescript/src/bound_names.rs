// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The imports expanded to one record for each name that the code binds (`_named_imports`).
//!
//! A named import binds one name. A namespace import (`import * as ns`) and `export * from` bind
//! the whole export set of the target module, so each exported name is one record: the interface
//! rule then decides each name. The export set is read from the written `export` statements, and
//! the hops `export { X } from` and `export * from` are followed with the targets of the module
//! resolver. No symbol table is needed (import level, AD-2390).

use std::collections::{BTreeMap, HashMap};

use archkeel_facts::envelope::Target;
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::FactId;
use archkeel_facts::ImportFact;

use crate::collected::{import_section, Facts, ImportRecord, Records};
use crate::import_bindings::ImportBinding;
use crate::kept::{Kept, Pending};
use crate::source::FileSite;

/// The most re-export hops that one export set follows.
const MAX_HOPS: usize = 16;

/// A written `export ... from` statement of a file.
struct Hop<'a> {
    binding: &'a ImportBinding,
    target: &'a Target,
}

/// The export set of one module: each exported name with the route of the name, one `module.name`
/// for each hop. The set is incomplete when a hop has no readable target or the module exports a
/// run-time value.
#[derive(Default)]
pub(crate) struct Names {
    pub routes: BTreeMap<String, Vec<String>>,
    pub complete: bool,
}

struct Context<'a> {
    kept: &'a BTreeMap<String, Kept>,
    hops: HashMap<&'a str, Vec<Hop<'a>>>,
}

/// Cross-file export table built once from the collected import records and targets.
pub(crate) struct ExportIndex<'a> {
    context: Context<'a>,
}

impl<'a> ExportIndex<'a> {
    pub(crate) fn new(
        imports: &'a [ImportRecord],
        targets: &'a [Target],
        kept: &'a BTreeMap<String, Kept>,
        sites: &'a HashMap<String, FileSite>,
    ) -> Self {
        let by_id: HashMap<&str, &ImportRecord> = imports
            .iter()
            .map(|record| (record.id.as_str(), record))
            .collect();
        Self {
            context: Context {
                kept,
                hops: hops_from_parts(targets, kept, sites, &by_id),
            },
        }
    }

    pub(crate) fn names_of(&self, module: &str, file: &str) -> Names {
        names_of(module, file, &self.context, &mut Vec::new())
    }
}

/// `_named_imports`.
pub(crate) fn expand(facts: &Facts, pending: &Pending, records: &mut Records) {
    let by_id: HashMap<&str, &ImportRecord> = import_section(facts)
        .iter()
        .map(|record| (record.id.as_str(), record))
        .collect();
    let context = Context {
        kept: &pending.kept,
        hops: hops_from_parts(&facts.imports, &pending.kept, &pending.sites, &by_id),
    };
    for target in &facts.imports {
        let Some(item) = by_id.get(target.import_id().as_str()) else {
            continue;
        };
        let bindings = pending.sites.get(item.id.as_str()).and_then(|site| {
            let kept = pending.kept.get(&site.rel)?;
            kept.bindings.get(&(site.line, site.column))
        });
        let Some(own) = bindings else {
            let mut record = (*item).clone();
            record.data.data_mut().symbols_known |= module_object(pending, item, target);
            records.imports.push(record);
            records.targets.push(target.clone());
            continue;
        };
        let mut ordinal = 0_i64;
        let mut push = |record: ImportRecord, records: &mut Records| {
            let id = stable_id(
                "IMP_BINDING",
                &[Part::Text(item.id.as_str()), Part::Number(ordinal)],
            );
            ordinal += 1;
            let mut record = record;
            record.id = FactId::new(id.as_str());
            records.imports.push(record);
            records.targets.push(target.with_import_id(&id));
        };
        for binding in own {
            for record in written(item, binding, target, &context) {
                push(record, records);
            }
        }
    }
}

/// The records of one binding: one for a name, one for each exported name of a whole module.
fn written(
    item: &ImportRecord,
    binding: &ImportBinding,
    target: &Target,
    context: &Context,
) -> Vec<ImportRecord> {
    let Target::Local {
        module,
        file,
        runtime_file: Some(_),
        ..
    } = target
    else {
        return vec![bound_record(item, binding)];
    };
    let names = names_of(module.as_str(), file, context, &mut Vec::new());
    if binding.namespace {
        if !names.complete || names.routes.is_empty() {
            let mut record = bound_record(item, binding);
            record.data.data_mut().route_complete = Some(names.complete);
            return vec![record];
        }
        return names
            .routes
            .iter()
            .map(|(name, route)| {
                let mut record = bound_record(item, binding);
                let data = record.data.data_mut();
                data.symbol = Some(name.clone());
                data.symbols_known = true;
                data.reexport_chain = Some(route.clone());
                data.route_complete = Some(true);
                record
            })
            .collect();
    }
    let mut record = bound_record(item, binding);
    let data = record.data.data_mut();
    data.symbols_known = true;
    match names.routes.get(&binding.imported) {
        Some(route) => {
            data.reexport_chain = Some(route.clone());
            data.route_complete = Some(true);
        }
        None => {
            data.reexport_chain = Some(vec![format!("{}.{}", module.as_str(), binding.imported)]);
            data.route_complete = Some(names.complete);
        }
    }
    vec![record]
}

/// The `export ... from` statements of each file, with the target of each.
fn hops_from_parts<'a>(
    targets: &'a [Target],
    kept: &'a BTreeMap<String, Kept>,
    sites: &'a HashMap<String, FileSite>,
    by_id: &HashMap<&str, &'a ImportRecord>,
) -> HashMap<&'a str, Vec<Hop<'a>>> {
    let mut found: HashMap<&str, Vec<Hop>> = HashMap::new();
    for target in targets {
        let Some(item) = by_id.get(target.import_id().as_str()) else {
            continue;
        };
        if !matches!(item.data, ImportFact::Reexport(_)) {
            continue;
        }
        let Some(site) = sites.get(item.id.as_str()) else {
            continue;
        };
        let own = kept
            .get(&site.rel)
            .and_then(|kept| kept.bindings.get(&(site.line, site.column)));
        for binding in own.into_iter().flatten() {
            found
                .entry(site.rel.as_str())
                .or_default()
                .push(Hop { binding, target });
        }
    }
    found
}

/// The export set of a module (`file`), followed through its re-export hops.
fn names_of(module: &str, file: &str, context: &Context, seen: &mut Vec<String>) -> Names {
    if seen.iter().any(|visited| visited == file) {
        // A cycle of re-exports gives names that the first visit has already counted.
        return Names {
            complete: true,
            ..Names::default()
        };
    }
    let mut names = Names::default();
    let Some(kept) = context.kept.get(file) else {
        return names;
    };
    if seen.len() >= MAX_HOPS || kept.has_error || kept.equals {
        return names;
    }
    names.complete = true;
    seen.push(file.to_owned());
    for local in &kept.locals {
        names
            .routes
            .insert(local.clone(), vec![format!("{module}.{local}")]);
    }
    let hops = context.hops.get(file).map_or(&[][..], Vec::as_slice);
    let (stars, named): (Vec<&Hop>, Vec<&Hop>) = hops
        .iter()
        .partition(|hop| hop.binding.namespace && hop.binding.local == "*");
    for hop in named {
        let exported = &hop.binding.local;
        let mut route = vec![format!("{module}.{exported}")];
        let (rest, complete) = follow(hop, context, seen);
        route.extend(rest);
        names.complete &= complete;
        names.routes.entry(exported.clone()).or_insert(route);
    }
    for hop in stars {
        let Target::Local {
            module: next_module,
            file: next_file,
            runtime_file: Some(_),
            ..
        } = hop.target
        else {
            // The names of a module that the scan cannot read are unknown.
            names.complete = false;
            continue;
        };
        let next = names_of(next_module.as_str(), next_file, context, seen);
        names.complete &= next.complete;
        for (name, rest) in next
            .routes
            .into_iter()
            .filter(|(name, _)| name != "default")
        {
            let mut route = vec![format!("{module}.{name}")];
            route.extend(rest);
            names.routes.entry(name).or_insert(route);
        }
    }
    seen.pop();
    names
}

/// The route that continues behind one named re-export, and whether it is complete.
fn follow(hop: &Hop, context: &Context, seen: &mut Vec<String>) -> (Vec<String>, bool) {
    let Target::Local {
        module,
        file,
        runtime_file: Some(_),
        ..
    } = hop.target
    else {
        return (Vec::new(), true);
    };
    if hop.binding.namespace {
        return (Vec::new(), true);
    }
    let next = names_of(module.as_str(), file, context, seen);
    let imported = &hop.binding.imported;
    let route = next
        .routes
        .get(imported)
        .cloned()
        .unwrap_or_else(|| vec![format!("{}.{imported}", module.as_str())]);
    (route, next.complete || next.routes.contains_key(imported))
}

/// Only a static import without bindings proves a whole-module import.
fn module_object(pending: &Pending, item: &ImportRecord, target: &Target) -> bool {
    let Target::Local {
        file,
        runtime_file: Some(_),
        ..
    } = target
    else {
        return false;
    };
    let source = pending
        .sites
        .get(item.id.as_str())
        .and_then(|s| pending.kept.get(&s.rel));
    matches!(
        item.data,
        ImportFact::Import(_) | ImportFact::ImportEquals(_)
    ) && !item.data.data().under_type_checking
        && !pending.partial
        && source.is_some_and(|s| !s.has_error)
        && pending.kept.get(file).is_some_and(|d| !d.has_error)
}

/// One record: the statement record with the written name in its data.
fn bound_record(item: &ImportRecord, binding: &ImportBinding) -> ImportRecord {
    let mut record = item.clone();
    let data = record.data.data_mut();
    data.symbol = (!binding.namespace).then(|| binding.imported.clone());
    data.binding = Some(binding.local.clone());
    data.symbols_known = false;
    data.source_binding_unique = binding.source_unique.then_some(true);
    data.reexport_chain = Some(Vec::new());
    data.type_only = Some(binding.type_only);
    data.under_type_checking = binding.type_only;
    record.fact_ids = Vec::new();
    record
}

#[cfg(test)]
#[path = "bound_names_tests.rs"]
mod tests;
