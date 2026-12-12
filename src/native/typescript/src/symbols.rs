// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Emits typed `Record<SymbolFact>` records for all scanned TypeScript/TSX modules.
//!
//! Combines syntactic declarations (`symbols_ast`) with export boundaries, local export aliases,
//! default exports, and cross-file re-exports (`symbols_reexports`). Unannotated types remain
//! honestly `None`.

use std::collections::{HashMap, HashSet};

use archkeel_facts::data::{CallableData, ClassData, ValueData};
use archkeel_facts::envelope::{FileFact, Target};
use archkeel_facts::ids::{EvidenceId, FactId};
use archkeel_facts::nested::{AttributeDeclaration, MemberInventory, Parameter};
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::{ClassKind, InventoryStatus, MemberKind, MethodKind, SymbolCategory};
use archkeel_facts::{Record, SymbolFact};

use crate::collected::ImportRecord;
use crate::collection::Collection;
use crate::kept::Kept;
use crate::source::FileSite;
use crate::symbols_emit::{declared_header, member_vis, private_vis, public_vis, EmitSink};
use crate::symbols_reexports::{
    emit_local_and_default_exports, emit_sourced_reexports, imported_bindings, update_uniqueness,
};
use crate::symbols_types::{ClassFlavor, Decl, DeclKind, FieldDecl, MethodDecl, SignatureDecl};

/// Build all `SymbolFact` records for `collection` and sort them deterministically by `id`.
pub(crate) fn build(collection: &mut Collection<'_>) -> Vec<Record<SymbolFact>> {
    let files = &collection.files;
    let imports = &collection.imports;
    let targets = &collection.targets;
    let kept_map = &collection.kept;
    let sites = &collection.sites;
    let mut sink = EmitSink::new(&mut collection.evidence, &mut collection.gaps);
    let mut exported_per_file: HashMap<String, HashSet<String>> = HashMap::new();

    for file in files {
        let Some(kept) = kept_map.get(&file.rel_path) else {
            continue;
        };
        let direct_local_exports: HashSet<&str> = kept
            .declarations
            .local_exports
            .iter()
            .filter(|exp| !exp.aliased && exp.local == exp.exported)
            .map(|exp| exp.local.as_str())
            .collect();
        let local_top_names: HashSet<String> = kept
            .declarations
            .items
            .iter()
            .filter(|d| d.scope.is_empty())
            .map(|d| d.name.clone())
            .collect();
        let mut type_counts: HashMap<(&[String], &str), usize> = HashMap::new();
        for decl in &kept.declarations.items {
            if matches!(decl.kind, DeclKind::Class { .. } | DeclKind::Namespace) {
                *type_counts
                    .entry((decl.scope.as_slice(), decl.name.as_str()))
                    .or_default() += 1;
            }
        }

        let mut ns_parents: HashMap<String, FactId> = HashMap::new();
        let mut file_exported = HashSet::new();
        for decl in &kept.declarations.items {
            let is_top = decl.scope.is_empty();
            let is_exported =
                decl.exported || (is_top && direct_local_exports.contains(decl.name.as_str()));
            if is_top && is_exported {
                file_exported.insert(decl.name.clone());
            }
            let merged = type_counts
                .get(&(decl.scope.as_slice(), decl.name.as_str()))
                .copied()
                .unwrap_or(0)
                > 1;
            emit_decl(file, decl, is_exported, merged, &mut ns_parents, &mut sink);
        }

        emit_test_callbacks(file, kept, imports, targets, sites, &mut sink);
        let imported = imported_bindings(&file.rel_path, kept, imports, targets, sites);
        emit_local_and_default_exports(
            file,
            kept,
            &local_top_names,
            &imported,
            &mut file_exported,
            &mut sink,
        );
        exported_per_file.insert(file.rel_path.clone(), file_exported);
    }

    emit_sourced_reexports(
        files,
        kept_map,
        imports,
        targets,
        sites,
        &mut exported_per_file,
        &mut sink,
    );
    update_uniqueness(&mut sink.records);
    sink.records.sort_by(|left, right| left.id.cmp(&right.id));
    sink.records
}

fn qualified_of(module: &str, scope: &[String], name: &str) -> String {
    scope
        .iter()
        .chain([&name.to_owned()])
        .fold(module.to_owned(), |acc, part| format!("{acc}.{part}"))
}

fn parent_of(
    module: &str,
    scope: &[String],
    ns_parents: &HashMap<String, FactId>,
) -> Option<(String, FactId)> {
    if scope.is_empty() {
        return None;
    }
    let parent_q = scope
        .iter()
        .fold(module.to_owned(), |acc, part| format!("{acc}.{part}"));
    let parent_id = ns_parents.get(&parent_q)?.clone();
    Some((parent_q, parent_id))
}

fn emit_decl(
    file: &FileFact,
    decl: &Decl,
    is_exported: bool,
    merged: bool,
    ns_parents: &mut HashMap<String, FactId>,
    sink: &mut EmitSink<'_>,
) {
    let module = file.module.as_str();
    let qualified = qualified_of(module, &decl.scope, &decl.name);
    let parent = parent_of(module, &decl.scope, ns_parents);
    let vis = if is_exported {
        let spelling = if decl.default_named {
            "export default"
        } else {
            "export"
        };
        public_vis(spelling)
    } else {
        private_vis(&decl.name)
    };
    let id = sink.unique_id(
        "TSDEF",
        module,
        &qualified,
        decl.span.line,
        decl.span.column,
    );
    let evd = sink.cite(&file.rel_path, &decl.span);
    let header = declared_header(file, &decl.name, qualified.clone(), parent, vis);

    match &decl.kind {
        DeclKind::Function {
            is_async,
            overload_sig,
            annotation,
            signature,
        } => {
            let mut data = CallableData::declared(header, None);
            data.is_async = (*is_async).then_some(true);
            data.overload_signature = *overload_sig;
            if let Some(ann) = annotation {
                data.annotation = Nullable::Value(ann.clone());
            }
            if let Some(sig) = signature {
                fill_signature(&file.rel_path, sig, &mut data, sink);
            }
            sink.push_symbol(id, qualified, evd, SymbolFact::Function(data));
        }
        DeclKind::Class {
            kind,
            fields,
            methods,
            enum_members,
            fields_partial,
            methods_partial,
        } => {
            emit_class(
                file,
                header,
                id,
                evd,
                (*kind, fields, methods, enum_members),
                (*fields_partial, *methods_partial, merged),
                sink,
            );
        }
        DeclKind::TypeAlias { alias } => {
            let mut data = ValueData::declared(header, Some(SymbolCategory::TypeAlias));
            data.alias = alias.clone();
            sink.push_symbol(id, qualified, evd, SymbolFact::TypeAlias(data));
        }
        DeclKind::Constant { annotation } => {
            let mut data = ValueData::declared(header, Some(SymbolCategory::Constant));
            if let Some(ann) = annotation {
                data.annotation = Nullable::Value(ann.clone());
            }
            sink.push_symbol(id, qualified, evd, SymbolFact::Constant(data));
        }
        DeclKind::Binding { annotation } => {
            let mut data = ValueData::declared(header, None);
            if let Some(ann) = annotation {
                data.annotation = Nullable::Value(ann.clone());
            }
            sink.push_symbol(id, qualified, evd, SymbolFact::Binding(data));
        }
        DeclKind::Namespace => {
            ns_parents
                .entry(qualified.clone())
                .or_insert_with(|| id.clone());
            let data = ValueData::declared(header, None);
            sink.push_symbol(id, qualified, evd, SymbolFact::Binding(data));
        }
    }
}

fn emit_class(
    file: &FileFact,
    header: archkeel_facts::data::Declared,
    class_id: FactId,
    evd: String,
    (flavor, fields, methods, enum_members): (ClassFlavor, &[FieldDecl], &[MethodDecl], &[String]),
    (mut fields_partial, mut methods_partial, merged): (
        Option<&'static str>,
        Option<&'static str>,
        bool,
    ),
    sink: &mut EmitSink<'_>,
) {
    let class_qualified = header.qualified_name.clone();
    let module = file.module.as_str();
    if merged {
        let msg = "Declaration merging may add members";
        fields_partial.get_or_insert(msg);
        methods_partial.get_or_insert(msg);
    }
    let class_kind = match flavor {
        ClassFlavor::Class => ClassKind::Class,
        ClassFlavor::Interface => ClassKind::Protocol,
        ClassFlavor::Enum => ClassKind::Enum,
    };
    let attributes: Vec<AttributeDeclaration> = fields
        .iter()
        .map(|field| {
            let fq = format!("{class_qualified}.{}", field.name);
            let field_id = sink.unique_id("TSFLD", module, &fq, field.span.line, field.span.column);
            let field_evd = sink.cite(&file.rel_path, &field.span);
            AttributeDeclaration {
                annotation: field.annotation.clone(),
                constant: Nullable::Absent,
                decorator_evidence_ids: None,
                decorators: None,
                definition_id: field_id,
                evidence_ids: vec![EvidenceId::new(field_evd)],
                inferred_builtin_type: None,
                literal_value: field.literal_value.clone(),
                name: field.name.clone(),
                is_static: field.is_static.then_some(true),
                visibility: member_vis(&field.access),
            }
        })
        .collect();
    let field_ids: Vec<FactId> = attributes.iter().map(|a| a.definition_id.clone()).collect();
    let mut method_ids = Vec::with_capacity(methods.len());
    for method in methods {
        let mq = format!("{class_qualified}.{}", method.name);
        let method_id = sink.unique_id("TSDEF", module, &mq, method.span.line, method.span.column);
        method_ids.push(method_id.clone());
        let method_evd = sink.cite(&file.rel_path, &method.span);
        let method_header = declared_header(
            file,
            &method.name,
            mq.clone(),
            Some((class_qualified.clone(), class_id.clone())),
            member_vis(&method.access),
        );
        let mut call = CallableData::declared(method_header, Some(method.kind));
        call.is_async = method.is_async.then_some(true);
        call.accessor_kind = method.accessor_kind.map(str::to_owned);
        if matches!(method.kind, MethodKind::Instance | MethodKind::Constructor) {
            call.receiver_parameter = Nullable::Value("this".to_owned());
        }
        fill_signature(&file.rel_path, &method.signature, &mut call, sink);
        sink.push_symbol(method_id, mq, method_evd, SymbolFact::Method(call));
    }

    let mut data = ClassData::declared(header, class_kind);
    data.attribute_declarations = attributes;
    data.member_inventories = vec![
        inventory(MemberKind::Attribute, field_ids, fields_partial),
        inventory(MemberKind::Method, method_ids, methods_partial),
    ];
    if flavor == ClassFlavor::Enum {
        data.enum_members = Some(enum_members.to_vec());
    }
    sink.push_symbol(class_id, class_qualified, evd, SymbolFact::Class(data));
}

fn inventory(
    kind: MemberKind,
    definition_ids: Vec<FactId>,
    partial: Option<&'static str>,
) -> MemberInventory {
    MemberInventory {
        definition_ids,
        kind,
        reason: partial.map(str::to_owned),
        schema_version: "1.0.0".to_owned(),
        status: if partial.is_none() {
            InventoryStatus::Complete
        } else {
            InventoryStatus::Partial
        },
    }
}

fn fill_signature(
    rel: &str,
    sig: &SignatureDecl,
    call: &mut CallableData,
    sink: &mut EmitSink<'_>,
) {
    call.signature_complete = Some(sig.complete);
    call.signature_evidence_id = sink.cite_signature_span(rel, &sig.site);
    call.parameter_list_evidence_id = sig
        .params_span
        .as_ref()
        .and_then(|s| sink.cite_signature_span(rel, s));
    call.parameters = sig
        .parameters
        .iter()
        .map(|param| Parameter {
            name: param.name.clone(),
            kind: param.kind.to_owned(),
            annotation: param.annotation.clone(),
            annotation_evidence_id: param
                .annotation_span
                .as_ref()
                .and_then(|s| sink.cite_signature_span(rel, s)),
            position_evidence_id: sink.cite_signature_span(rel, &param.position_span),
            default: param.default.clone(),
            default_known: true,
            shape: None,
        })
        .collect();
    if let Some(ret) = &sig.returns {
        call.returns = Some(ret.clone());
        call.returns_evidence_id = sig
            .returns_span
            .as_ref()
            .and_then(|s| sink.cite_signature_span(rel, s));
    }
}

#[cfg(test)]
#[path = "symbols_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "symbols_edge_tests.rs"]
mod edge_tests;

fn emit_test_callbacks(
    file: &FileFact,
    kept: &Kept,
    imports: &[ImportRecord],
    targets: &[Target],
    sites: &HashMap<String, FileSite>,
    sink: &mut EmitSink<'_>,
) {
    if kept.declarations.test_callbacks.is_empty() {
        return;
    }
    let mut registered = HashSet::new();
    for (record, target) in imports.iter().zip(targets) {
        let known_framework = match target {
            Target::Builtin { name, .. } => name == "node:test",
            Target::External { package, .. } => {
                matches!(package.as_str(), "vitest" | "@jest/globals")
            }
            _ => false,
        };
        if !known_framework {
            continue;
        }
        let Some(site) = sites
            .get(record.id.as_str())
            .filter(|site| site.rel == file.rel_path)
        else {
            continue;
        };
        let Some(bindings) = kept.bindings.get(&(site.line, site.column)) else {
            continue;
        };
        registered.extend(bindings.iter().filter_map(|binding| {
            (!binding.type_only && matches!(binding.imported.as_str(), "test" | "it"))
                .then_some(binding.local.as_str())
        }));
    }
    let mut occurrences = HashMap::<&str, usize>::new();
    for binding in kept.bindings.values().flatten() {
        *occurrences.entry(binding.local.as_str()).or_default() += 1;
    }
    for declaration in kept
        .declarations
        .items
        .iter()
        .filter(|item| item.scope.is_empty())
    {
        *occurrences.entry(declaration.name.as_str()).or_default() += 1;
    }
    for callback in &kept.declarations.test_callbacks {
        if callback.title.is_empty()
            || !registered.contains(callback.callee.as_str())
            || occurrences.get(callback.callee.as_str()) != Some(&1)
        {
            continue;
        }
        let module = file.module.as_str();
        let qualified = format!("{module}.{}", callback.title);
        let id = sink.unique_id(
            "TSDEF",
            module,
            &qualified,
            callback.span.line,
            callback.span.column,
        );
        let evidence = sink.cite(&file.rel_path, &callback.span);
        let header = declared_header(
            file,
            &callback.title,
            qualified.clone(),
            None,
            private_vis(&callback.title),
        );
        let mut data = CallableData::declared(header, None);
        data.is_test = Some(true);
        sink.push_symbol(id, qualified, evidence, SymbolFact::Function(data));
    }
}
