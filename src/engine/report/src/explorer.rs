// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The source records of an Explorer scan, with their original identities and evidence.

use std::collections::HashMap;

use archkeel_facts::data::{entry_points::EntryPoints, AliasOperand, CallableData};
use archkeel_facts::envelope::{DirectCall, Facts, SourceCallCandidate, Target};
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName, PackageName};
use archkeel_facts::measures::FileMeasures;
use archkeel_facts::nested::{CallOperation, MemberInventory, Parameter, VisibilityDetail};
use archkeel_facts::nullable::Nullable;
use archkeel_facts::type_shape::{Binding, TypeShape};
use archkeel_facts::vocab::{
    ClassKind, EvidenceClass, InventoryStatus, MemberKind, MethodKind, Status,
};
use archkeel_facts::{CallFact, CommonData, FactData, ImportFact, Record, Section, SymbolFact};
use schemars::JsonSchema;
use serde::Serialize;

mod files;
pub(crate) use files::FileReference;
pub use files::ObservedFile;
use files::{file_reference, Files};

/// The Explorer records that one collection supplies.
#[derive(Serialize, JsonSchema)]
#[schemars(description = "")]
pub struct ExplorerPart {
    pub(crate) part: Option<String>,
    pub(crate) language: &'static str,
    pub(crate) files: Vec<ObservedFile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) measures: Option<Vec<FileMeasures>>,
    pub(crate) symbols: Option<Vec<Symbol>>,
    pub(crate) calls: Option<Vec<Call>>,
    pub(crate) imports: Option<Vec<Import>>,
    /// The entry points that manifests and files prove; null when the language has no reader.
    pub(crate) entry_points: Option<EntryPoints>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) source_call_candidates: Vec<SourceCallCandidate>,
}

impl ExplorerPart {
    /// Bind the collected records to their containing system part.
    pub fn set_part(&mut self, part: String) {
        self.part = Some(part);
    }
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct Symbol {
    pub(crate) id: FactId,
    kind: String,
    pub(crate) evidence_ids: Vec<EvidenceId>,
    pub(crate) module: Option<String>,
    module_file: Option<FileReference>,
    pub(crate) qualified_name: Option<String>,
    lexical_parent_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "VisibilityDetail")]
    visibility_detail: Option<VisibilityDetail>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "ClassKind")]
    class_kind: Option<ClassKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Vec<String>")]
    enum_members: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    attributes: Option<Vec<Attribute>>,
    method_kind: Option<MethodKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    is_test: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) body_end_line: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    parameters: Option<Vec<Parameter>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    signature_complete: Option<bool>,
    /// Whether the compiler named the definition of each written type of the signature. It says
    /// nothing about the text of the signature (`signature_complete`) and nothing about a contract.
    #[serde(skip_serializing_if = "Option::is_none")]
    type_resolution: Option<TypeResolution>,
    #[serde(skip_serializing_if = "Option::is_none")]
    signature_evidence_id: Option<EvidenceId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    parameter_list_evidence_id: Option<EvidenceId>,
    #[serde(skip_serializing_if = "Nullable::is_absent")]
    returns: Nullable<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "TypeShape")]
    returns_shape: Option<TypeShape>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "u8")]
    returns_error_index: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    returns_evidence_id: Option<EvidenceId>,
    #[serde(skip_serializing_if = "Nullable::is_absent")]
    annotation: Nullable<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    alias: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    alias_operands: Option<Vec<AliasOperand>>,
    accessor_kind: Option<String>,
    property_operation: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    property_names: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    member_inventories: Option<Vec<Inventory>>,
}

/// How far the producer resolved the written types of one signature.
#[derive(Clone, Copy, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum TypeResolution {
    /// Each written type has a shape and no name in it is unproven.
    Complete,
    /// Each written type has a shape, and at least one name in it is unproven.
    Partial,
    /// The signature text is not complete, or a written type has no shape.
    Unpublished,
}

fn unproven_name(shape: &TypeShape) -> bool {
    match shape {
        TypeShape::Named { binding, .. } => matches!(binding, Binding::Unproven { .. }),
        TypeShape::Applied { head, args, .. } => {
            unproven_name(head) || args.iter().any(unproven_name)
        }
        TypeShape::Collection { args, .. } => args.iter().any(unproven_name),
        TypeShape::Union { arms, .. } => arms.iter().any(unproven_name),
        TypeShape::Annotated { inner, .. } => unproven_name(inner),
        TypeShape::Forward { .. } | TypeShape::Unreadable { .. } => true,
        _ => false,
    }
}

fn type_resolution(call: &CallableData) -> TypeResolution {
    let written =
        |text: &Option<String>, shape: &Option<TypeShape>| text.is_none() || shape.is_some();
    let shaped = call.signature_complete == Some(true)
        && call
            .parameters
            .iter()
            .all(|p| written(&p.annotation, &p.shape))
        && written(&call.returns, &call.returns_shape);
    if !shaped {
        return TypeResolution::Unpublished;
    }
    let unproven = call
        .parameters
        .iter()
        .filter_map(|p| p.shape.as_ref())
        .chain(call.returns_shape.as_ref())
        .any(unproven_name);
    if unproven {
        TypeResolution::Partial
    } else {
        TypeResolution::Complete
    }
}

#[derive(Serialize, JsonSchema)]
struct Attribute {
    definition_id: FactId,
    name: String,
    annotation: Option<String>,
    #[serde(rename = "static", skip_serializing_if = "Option::is_none")]
    is_static: Option<bool>,
    evidence_ids: Vec<EvidenceId>,
}

#[derive(Serialize, JsonSchema)]
struct Inventory {
    definition_ids: Vec<FactId>,
    kind: MemberKind,
    status: InventoryStatus,
}

fn inventory(data: &MemberInventory) -> Inventory {
    Inventory {
        definition_ids: data.definition_ids.clone(),
        kind: data.kind,
        status: data.status,
    }
}

fn symbol(row: &Record<SymbolFact>, files: &Files<'_>) -> Symbol {
    let fields = FactData::fields(row.payload());
    let alias = match row.payload() {
        SymbolFact::TypeAlias(data) => Some(data),
        _ => None,
    };
    let (method, class, visibility_detail) = match row.payload() {
        SymbolFact::Method(method) | SymbolFact::Function(method) => {
            (Some(method), None, &method.visibility_detail)
        }
        SymbolFact::Class(class) => (None, Some(class), &class.visibility_detail),
        SymbolFact::Constant(value)
        | SymbolFact::TypeAlias(value)
        | SymbolFact::Binding(value)
        | SymbolFact::Alias(value)
        | SymbolFact::DynamicBinding(value)
        | SymbolFact::StaticConstant(value)
        | SymbolFact::Macro(value)
        | SymbolFact::Attribute(value) => (None, None, &value.visibility_detail),
    };
    Symbol {
        id: row.fact_id().clone(),
        kind: FactData::wire_kind(row.payload()).to_owned(),
        module: fields.module.flatten().map(str::to_owned),
        module_file: fields
            .module
            .flatten()
            .map(|name| file_reference(files, name, None)),
        qualified_name: fields.qualified_name.map(str::to_owned),
        lexical_parent_id: fields.lexical_parent_id.map(str::to_owned),
        visibility_detail: Some(visibility_detail.clone()),
        class_kind: class.and_then(|c| c.class_kind),
        enum_members: class.and_then(|c| c.enum_members.clone()),
        method_kind: method.and_then(|m| m.method_kind),
        is_test: method.and_then(|m| m.is_test),
        body_end_line: method.and_then(|m| m.body_end_line),
        parameters: method.map(|m| m.parameters.clone()),
        signature_complete: method.and_then(|m| m.signature_complete),
        type_resolution: method.map(type_resolution),
        signature_evidence_id: method.and_then(|m| m.signature_evidence_id.clone()),
        parameter_list_evidence_id: method.and_then(|m| m.parameter_list_evidence_id.clone()),
        returns: method.map_or(Nullable::Absent, |m| {
            m.returns.clone().map_or(Nullable::Null, Nullable::Value)
        }),
        returns_shape: method.and_then(|m| m.returns_shape.clone()),
        returns_error_index: method.and_then(|m| m.returns_error_index),
        returns_evidence_id: method.and_then(|m| m.returns_evidence_id.clone()),
        annotation: method.map_or(Nullable::Absent, |m| m.annotation.clone()),
        alias: alias.and_then(|data| data.alias.clone()),
        alias_operands: alias.and_then(|data| data.alias_operands.clone()),
        accessor_kind: method.and_then(|m| m.accessor_kind.clone()),
        property_operation: method
            .and_then(|m| m.property_binding.as_ref())
            .map(|p| p.operation.clone()),
        property_names: class.and_then(|c| c.property_members.clone()),
        attributes: class.map(|c| {
            c.attribute_declarations
                .iter()
                .map(|attr| Attribute {
                    definition_id: attr.definition_id.clone(),
                    name: attr.name.clone(),
                    annotation: attr.annotation.clone(),
                    is_static: attr.is_static,
                    evidence_ids: attr.evidence_ids.clone(),
                })
                .collect()
        }),
        member_inventories: class.map(|c| c.member_inventories.iter().map(inventory).collect()),
        evidence_ids: row.evidence_ids.clone(),
    }
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RelationProvenance {
    Observed,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct Call {
    pub(crate) id: FactId,
    pub(crate) provenance: RelationProvenance,
    pub(crate) evidence_class: &'static str,
    pub(crate) source_module: String,
    pub(crate) source_file: FileReference,
    #[serde(skip_serializing_if = "Nullable::is_absent")]
    pub(crate) source_definition_id: Nullable<FactId>,
    pub(crate) target_definition_id: Option<FactId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) written_operation: Option<CallOperation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) expression_evidence_id: Option<EvidenceId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) written_source_root: Option<ModuleName>,
    #[serde(skip_serializing_if = "Nullable::is_absent")]
    pub(crate) binding_import_id: Nullable<FactId>,
    pub(crate) expression: String,
    pub(crate) targets: Vec<String>,
    #[schemars(with = "String")]
    pub(crate) status: Status,
    pub(crate) reason: Option<String>,
    pub(crate) candidates_truncated: bool,
    pub(crate) candidate_count: i64,
    pub(crate) evidence_ids: Vec<EvidenceId>,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct Import {
    pub(crate) id: FactId,
    pub(crate) provenance: RelationProvenance,
    pub(crate) evidence_class: &'static str,
    pub(crate) source_module: String,
    pub(crate) source_file: FileReference,
    pub(crate) target_module: String,
    pub(crate) target_file: Option<FileReference>,
    pub(crate) symbol: Option<String>,
    pub(crate) specifier: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Vec<String>")]
    pub(crate) reexport_chain: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "bool")]
    pub(crate) route_complete: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "String")]
    pub(crate) published_as: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "String")]
    pub(crate) binding: Option<String>,
    pub(crate) inferred_receiver: bool,
    pub(crate) resolution: &'static str,
    pub(crate) reason: Option<String>,
    pub(crate) evidence_ids: Vec<EvidenceId>,
}

fn call(
    row: &Record<CallFact>,
    witness: Option<&DirectCall>,
    compiler_import: Option<&FactId>,
    files: &Files<'_>,
    linked: bool,
) -> Call {
    let d = row.payload().data();
    let written = d.written_target.as_ref().filter(|_| linked);
    Call {
        id: row.fact_id().clone(),
        provenance: RelationProvenance::Observed,
        evidence_class: EvidenceClass::as_str(row.evidence_class),
        source_module: ModuleName::as_str(&d.source_module).to_owned(),
        source_file: file_reference(files, d.source_module.as_str(), None),
        source_definition_id: d.source_definition_id.clone(),
        target_definition_id: written
            .map(|target| target.definition_id.clone())
            .or_else(|| witness.map(|(_, declaration, _)| declaration.clone()))
            .or_else(|| d.compiler_target.clone().filter(|_| linked)),
        written_operation: written.map(|target| target.operation),
        expression_evidence_id: written.map(|target| target.expression_evidence_id.clone()),
        written_source_root: written.map(|target| target.source_root.clone()),
        binding_import_id: match witness {
            Some((_, _, Some(binding))) => Nullable::Value(binding.clone()),
            Some((_, _, None)) => Nullable::Null,
            None if linked && d.compiler_target.is_some() => compiler_import
                .cloned()
                .map_or(Nullable::Absent, Nullable::Value),
            None if written.is_some() => Nullable::Null,
            None => Nullable::Absent,
        },
        expression: d.expression.clone(),
        targets: d.targets.clone(),
        status: d.status,
        reason: d.reason.clone(),
        candidates_truncated: d.candidates_truncated,
        candidate_count: d.candidate_count,
        evidence_ids: row.evidence_ids.clone(),
    }
}

fn import(row: &Record<ImportFact>, target: Option<&Target>, files: &Files<'_>) -> Import {
    let d = ImportFact::data(row.payload());
    let target_file = match target {
        Some(Target::Local { module, file, .. }) => {
            Some(file_reference(files, module.as_str(), Some(file)))
        }
        _ => None,
    };
    let (resolution, target, reason) = match target {
        Some(Target::Local { module, .. }) => ("local", ModuleName::as_str(module), None),
        Some(Target::External { package, .. }) => ("external", PackageName::as_str(package), None),
        Some(Target::Builtin { name, .. }) => ("builtin", String::as_str(name), None),
        Some(Target::Unresolved { reason, .. }) => (
            "unresolved",
            ModuleName::as_str(&d.target_module),
            Some(reason.clone()),
        ),
        None => ("unknown", ModuleName::as_str(&d.target_module), None),
    };
    Import {
        id: row.fact_id().clone(),
        provenance: RelationProvenance::Observed,
        evidence_class: EvidenceClass::as_str(row.evidence_class),
        source_module: ModuleName::as_str(&d.source_module).to_owned(),
        source_file: file_reference(files, d.source_module.as_str(), None),
        target_module: target.to_owned(),
        target_file,
        symbol: d.symbol.clone(),
        specifier: d.specifier.clone(),
        reexport_chain: d.reexport_chain.clone(),
        route_complete: d.route_complete,
        published_as: d.published_as.clone(),
        binding: d.binding.clone(),
        inferred_receiver: d.inferred_receiver,
        resolution,
        reason,
        evidence_ids: row.evidence_ids.clone(),
    }
}

/// Project only collected sections. A missing section stays null even when another was read.
pub fn explorer_parts(
    reply: Option<(&Facts, bool)>,
    enabled: bool,
    entry_points: Option<EntryPoints>,
    measures: Option<&[FileMeasures]>,
) -> Vec<ExplorerPart> {
    match reply {
        Some((facts, linked)) if enabled => vec![project(facts, linked, entry_points, measures)],
        _ => Vec::new(),
    }
}

fn project(
    facts: &Facts,
    linked: bool,
    entry_points: Option<EntryPoints>,
    measures: Option<&[FileMeasures]>,
) -> ExplorerPart {
    let language = facts.analysis_capabilities().language.as_str();
    let mut part = ExplorerPart {
        part: None,
        language,
        files: facts.files.iter().map(ObservedFile::from).collect(),
        measures: measures.map(<[_]>::to_vec),
        symbols: None,
        calls: None,
        source_call_candidates: facts.source_call_candidates.clone(),
        imports: None,
        entry_points,
    };
    let targets: HashMap<_, _> = facts.imports.iter().map(|t| (t.import_id(), t)).collect();
    let direct: HashMap<_, _> = facts
        .direct_calls
        .iter()
        .flatten()
        .map(|witness @ (site, _, _)| (site, witness))
        .collect();
    let mut files = Files::new();
    for file in &facts.files {
        files.entry(file.module.as_str()).or_default().push(file);
    }
    for section in &facts.sections {
        match section {
            Section::Symbols(rows) => {
                part.symbols = Some(rows.iter().map(|row| symbol(row, &files)).collect());
            }
            Section::Calls(rows) => {
                part.calls = Some(
                    rows.iter()
                        .map(|row| {
                            let import = row.fact_ids.first().filter(|id| targets.contains_key(id));
                            let witness = direct.get(row.fact_id()).copied();
                            call(row, witness, import, &files, linked)
                        })
                        .collect(),
                )
            }
            Section::Imports(rows) => {
                part.imports = Some(
                    rows.iter()
                        .map(|row| import(row, targets.get(row.fact_id()).copied(), &files))
                        .collect(),
                )
            }
            _ => {}
        }
    }
    part
}

#[cfg(test)]
#[path = "../tests/unit/explorer_tests.rs"]
mod tests;
