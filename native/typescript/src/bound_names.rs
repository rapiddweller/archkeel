// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The imports expanded to one record for each name that the statement writes (`_named_imports`).
//! A named import and a named re-export carry the written name and its route: the name in the
//! target module, and one more hop where the target module re-exports it by name. The route
//! needs no symbol table (import level, AD-2390).

use std::collections::HashMap;

use archkeel_facts::envelope::Target;
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::FactId;
use archkeel_facts::ImportFact;

use crate::collected::{import_section, Facts, ImportRecord, Records};
use crate::import_bindings::ImportBinding;
use crate::kept::{Kept, Pending};

/// The names that a module re-exports by name: `(file, exported name)` to the name in the source
/// module and the target of the re-export.
type Reexports<'a> = HashMap<(&'a str, &'a str), (&'a str, &'a Target)>;

/// `_named_imports`.
pub(crate) fn expand(facts: &Facts, pending: &Pending, records: &mut Records) {
    let by_id: HashMap<&str, &ImportRecord> = import_section(facts)
        .iter()
        .map(|record| (record.id.as_str(), record))
        .collect();
    let reexports = reexports(facts, pending, &by_id);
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
        for (ordinal, binding) in (0_i64..).zip(own.iter()) {
            let bound_id = stable_id(
                "IMP_BINDING",
                &[Part::Text(item.id.as_str()), Part::Number(ordinal)],
            );
            let mut record = bound_record(item, &bound_id, binding);
            route(&mut record, pending, &reexports, target, binding);
            records.imports.push(record);
            records.targets.push(target.with_import_id(&bound_id));
        }
    }
}

/// The named re-exports of each module, from the `export ... from` records.
fn reexports<'a>(
    facts: &'a Facts,
    pending: &'a Pending,
    by_id: &HashMap<&str, &'a ImportRecord>,
) -> Reexports<'a> {
    let mut found = HashMap::new();
    for target in &facts.imports {
        let Some(item) = by_id.get(target.import_id().as_str()) else {
            continue;
        };
        if !matches!(item.data, ImportFact::Reexport(_)) {
            continue;
        }
        let Some(site) = pending.sites.get(item.id.as_str()) else {
            continue;
        };
        let own = pending
            .kept
            .get(&site.rel)
            .and_then(|kept| kept.bindings.get(&(site.line, site.column)));
        for binding in own
            .into_iter()
            .flatten()
            .filter(|binding| !binding.namespace)
        {
            found.insert(
                (site.rel.as_str(), binding.local.as_str()),
                (binding.imported.as_str(), target),
            );
        }
    }
    found
}

/// Write the route of a name into the record: the name in the target module, then the hop of a
/// named re-export of the target module. The route is incomplete where the last module also
/// re-exports (a `export *` can give the name through another module).
fn route(
    record: &mut ImportRecord,
    pending: &Pending,
    reexports: &Reexports,
    target: &Target,
    binding: &ImportBinding,
) {
    let Target::Local {
        module,
        file,
        runtime_file: Some(_),
        ..
    } = target
    else {
        return;
    };
    let data = record.data.data_mut();
    let reexports_of = |file: &str| {
        pending
            .kept
            .get(file)
            .is_none_or(|kept: &Kept| kept.reexports)
    };
    if binding.namespace {
        data.route_complete = Some(!reexports_of(file));
        return;
    }
    let mut chain = vec![format!("{}.{}", module.as_str(), binding.imported)];
    let mut complete = !reexports_of(file);
    if let Some((imported, Target::Local { module, file, .. })) =
        reexports.get(&(file.as_str(), binding.imported.as_str()))
    {
        chain.push(format!("{}.{}", module.as_str(), imported));
        complete = !reexports_of(file);
    }
    data.symbols_known = true;
    data.reexport_chain = Some(chain);
    data.route_complete = Some(complete);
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
    matches!(item.data, ImportFact::Import(_))
        && !item.data.data().under_type_checking
        && !pending.partial
        && source.is_some_and(|s| !s.has_error)
        && pending.kept.get(file).is_some_and(|d| !d.has_error)
}

/// One expanded record: the statement record with the written name in its data.
fn bound_record(item: &ImportRecord, id: &str, binding: &ImportBinding) -> ImportRecord {
    let mut record = item.clone();
    let data = record.data.data_mut();
    data.symbol = (!binding.namespace).then(|| binding.imported.clone());
    data.binding = Some(binding.local.clone());
    data.symbols_known = false;
    data.reexport_chain = Some(Vec::new());
    data.type_only = Some(binding.type_only);
    data.under_type_checking = binding.type_only;
    record.id = FactId::new(id);
    record.fact_ids = Vec::new();
    record
}

#[cfg(test)]
#[path = "bound_names_tests.rs"]
mod tests;
