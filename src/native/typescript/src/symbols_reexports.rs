// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Re-export alias, local export alias, default export, and uniqueness resolution for symbols.

use std::collections::{BTreeMap, HashMap, HashSet};

use archkeel_facts::data::ValueData;
use archkeel_facts::envelope::{FileFact, Target};
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::SymbolCategory;
use archkeel_facts::{FactData, ImportFact, Record, SymbolFact};

use crate::bound_names::ExportIndex;
use crate::collected::ImportRecord;
use crate::import_bindings::ImportBinding;
use crate::kept::Kept;
use crate::source::FileSite;
use crate::symbols_emit::{declared_header, public_vis, EmitSink};
use crate::symbols_types::DefaultExport;

/// Map local imported bindings of `rel` to their resolved `(target_module, imported_name)`.
pub(crate) fn imported_bindings(
    rel: &str,
    kept: &Kept,
    imports: &[ImportRecord],
    targets: &[Target],
    sites: &HashMap<String, FileSite>,
) -> HashMap<String, Option<String>> {
    let mut map = HashMap::new();
    for (record, target) in imports.iter().zip(targets) {
        if !matches!(
            record.data,
            ImportFact::Import(_) | ImportFact::ImportType(_) | ImportFact::ImportEquals(_)
        ) {
            continue;
        }
        let Some(site) = sites.get(record.id.as_str()) else {
            continue;
        };
        if site.rel != rel {
            continue;
        }
        let Some(bindings) = kept.bindings.get(&(site.line, site.column)) else {
            continue;
        };
        for binding in bindings {
            let resolved = match target {
                Target::Local { module, .. } if binding.namespace => {
                    Some(module.as_str().to_owned())
                }
                Target::Local { module, .. } => {
                    Some(format!("{}.{}", module.as_str(), binding.imported))
                }
                _ => None,
            };
            map.insert(binding.local.clone(), resolved);
        }
    }
    map
}

/// Emit aliases for `export { a as b }`, imported `export { a }`, and `export default ...`.
pub(crate) fn emit_local_and_default_exports(
    file: &FileFact,
    kept: &Kept,
    local_top_names: &HashSet<String>,
    imported: &HashMap<String, Option<String>>,
    already_exported: &mut HashSet<String>,
    sink: &mut EmitSink<'_>,
) {
    let module = file.module.as_str();
    for exp in &kept.declarations.local_exports {
        if !exp.aliased && exp.local == exp.exported && local_top_names.contains(&exp.local) {
            already_exported.insert(exp.exported.clone());
            continue;
        }
        already_exported.insert(exp.exported.clone());
        let target = if local_top_names.contains(&exp.local) {
            Some(format!("{module}.{}", exp.local))
        } else {
            imported.get(&exp.local).cloned().flatten()
        };
        sink.push_alias(file, &exp.exported, target, "export", &exp.span);
    }
    if let Some(default_exp) = &kept.declarations.default_export {
        already_exported.insert("default".to_owned());
        match default_exp {
            DefaultExport::Alias { target, span } => {
                let resolved = if local_top_names.contains(target) {
                    Some(format!("{module}.{target}"))
                } else {
                    imported.get(target).cloned().flatten()
                };
                sink.push_alias(file, "default", resolved, "export default", span);
            }
            DefaultExport::Value { span } => {
                let qualified = format!("{module}.default");
                let id = sink.unique_id("TSDEF", module, &qualified, span.line, span.column);
                let evd = sink.cite(&file.rel_path, span);
                let header = declared_header(
                    file,
                    "default",
                    qualified.clone(),
                    None,
                    public_vis("export default"),
                );
                let mut data = ValueData::declared(header, Some(SymbolCategory::Constant));
                data.annotation = Nullable::Absent;
                sink.push_symbol(id, qualified, evd, SymbolFact::Constant(data));
            }
        }
    }
}

/// Emit `SymbolFact::Alias` records for `export { a as b } from`, `export * as ns from`, and `export * from`.
pub(crate) fn emit_sourced_reexports(
    files: &[FileFact],
    kept_map: &BTreeMap<String, Kept>,
    imports: &[ImportRecord],
    targets: &[Target],
    sites: &HashMap<String, FileSite>,
    exported_per_file: &mut HashMap<String, HashSet<String>>,
    sink: &mut EmitSink<'_>,
) {
    let files_by_rel: HashMap<&str, &FileFact> =
        files.iter().map(|f| (f.rel_path.as_str(), f)).collect();
    let index = ExportIndex::new(imports, targets, kept_map, sites);
    for (record, target) in imports.iter().zip(targets) {
        if !matches!(record.data, ImportFact::Reexport(_)) {
            continue;
        }
        let Some(site) = sites.get(record.id.as_str()) else {
            continue;
        };
        let Some(file) = files_by_rel.get(site.rel.as_str()) else {
            continue;
        };
        let Some(bindings) = kept_map
            .get(&site.rel)
            .and_then(|k| k.bindings.get(&(site.line, site.column)))
        else {
            continue;
        };
        let span = crate::source::Span {
            line: site.line,
            end_line: site.line,
            column: site.column,
            excerpt: record
                .data
                .data()
                .specifier
                .clone()
                .unwrap_or_else(|| "*".to_owned()),
            bytes: 0..0,
        };
        let seen = exported_per_file.entry(site.rel.clone()).or_default();
        for binding in bindings {
            emit_single_reexport(file, target, record, binding, &span, &index, seen, sink);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_single_reexport(
    file: &FileFact,
    target: &Target,
    record: &ImportRecord,
    binding: &ImportBinding,
    span: &crate::source::Span,
    index: &ExportIndex<'_>,
    seen: &mut HashSet<String>,
    sink: &mut EmitSink<'_>,
) {
    if !binding.namespace {
        seen.insert(binding.local.clone());
        let resolved = match target {
            Target::Local { module, .. } => {
                Some(format!("{}.{}", module.as_str(), binding.imported))
            }
            _ => None,
        };
        sink.push_alias(file, &binding.local, resolved, "export", &binding.span);
    } else if binding.local != "*" {
        seen.insert(binding.local.clone());
        let resolved = match target {
            Target::Local { module, .. } => Some(module.as_str().to_owned()),
            _ => None,
        };
        sink.push_alias(file, &binding.local, resolved, "export", &binding.span);
    } else {
        emit_star_reexport(file, target, record, span, index, seen, sink);
    }
}

fn emit_star_reexport(
    file: &FileFact,
    target: &Target,
    record: &ImportRecord,
    span: &crate::source::Span,
    index: &ExportIndex<'_>,
    seen: &mut HashSet<String>,
    sink: &mut EmitSink<'_>,
) {
    let module = file.module.as_str();
    match target {
        Target::Local {
            module: next_mod,
            file: next_file,
            runtime_file: Some(_),
            ..
        } => {
            let names = index.names_of(next_mod.as_str(), next_file);
            for (name, route) in names.routes {
                if name == "default" || !seen.insert(name.clone()) {
                    continue;
                }
                let origin = route.last().cloned();
                sink.push_alias(file, &name, origin, "export", span);
            }
            if !names.complete {
                let evd = record.evidence_ids.first().map_or_else(
                    || sink.cite(&file.rel_path, span),
                    |id| id.as_str().to_owned(),
                );
                sink.push_symbols_gap(
                    module,
                    &format!("Incomplete wildcard re-exports from {}", next_mod.as_str()),
                    &evd,
                );
            }
        }
        Target::External { package, .. } => {
            let evd = record.evidence_ids.first().map_or_else(
                || sink.cite(&file.rel_path, span),
                |id| id.as_str().to_owned(),
            );
            sink.push_symbols_gap(
                module,
                &format!(
                    "Cannot enumerate wildcard re-exports from external package: {}",
                    package.as_str()
                ),
                &evd,
            );
        }
        _ => {}
    }
}

/// Update `source_binding_unique` across all emitted records based on `qualified_name` multiplicity.
pub(crate) fn update_uniqueness(records: &mut [Record<SymbolFact>]) {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for record in records.iter() {
        if let Some(qname) = record.data.fields().qualified_name {
            *counts.entry(qname.to_owned()).or_default() += 1;
        }
    }
    for record in records.iter_mut() {
        let unique = record
            .data
            .fields()
            .qualified_name
            .is_some_and(|qname| counts.get(qname) == Some(&1));
        match &mut record.data {
            SymbolFact::Class(d) => d.source_binding_unique = unique,
            SymbolFact::Function(d) => {
                d.source_binding_unique = Some(unique);
                if !unique {
                    d.overloaded = Some(true);
                }
            }
            SymbolFact::Method(d) => {
                d.source_binding_unique = Some(unique);
            }
            SymbolFact::Constant(d)
            | SymbolFact::TypeAlias(d)
            | SymbolFact::Binding(d)
            | SymbolFact::Alias(d)
            | SymbolFact::DynamicBinding(d)
            | SymbolFact::StaticConstant(d)
            | SymbolFact::Macro(d)
            | SymbolFact::Attribute(d) => d.source_binding_unique = unique,
        }
    }
}
