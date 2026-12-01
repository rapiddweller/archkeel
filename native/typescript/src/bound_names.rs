// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The imports expanded to one record for each bound name (`_named_imports`). The record names
//! the imported symbol; it proves no export of the target (import level, AD-2390).

use std::collections::HashMap;

use archkeel_facts::envelope::Target;
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::FactId;

use crate::collected::{import_section, Facts, ImportRecord, Records};
use crate::import_bindings::ImportBinding;
use crate::kept::Pending;

/// `_named_imports`.
pub(crate) fn expand(facts: &Facts, pending: &Pending, records: &mut Records) {
    let by_id: HashMap<&str, &ImportRecord> = import_section(facts)
        .iter()
        .map(|record| (record.id.as_str(), record))
        .collect();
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
            records.imports.push(bound_record(item, &bound_id, binding));
            records.targets.push(target.with_import_id(&bound_id));
        }
    }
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
    matches!(item.data, archkeel_facts::ImportFact::Import(_))
        && !item.data.data().under_type_checking
        && !pending.partial
        && source.is_some_and(|s| !s.has_error)
        && pending.kept.get(file).is_some_and(|d| !d.has_error)
}

/// One expanded import record: the statement record with the bound name written into its data.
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
