// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Symbol facts from indexed Dart declarations.

use crate::import_survey::index::{Index, Kind, Owners};
use crate::import_survey::names::Gaps;
use crate::syntax::{DeclarationBody, Method, Span};
use archkeel_facts::data::{CallableData, ClassData, Declared, ValueData};
use archkeel_facts::identity::{package_of, stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName, PackageName};
use archkeel_facts::nested::{AttributeDeclaration, MemberInventory, VisibilityDetail};
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::{
    Area, ClassKind, EvidenceClass, ExceptionName, InventoryStatus, MemberKind, MethodKind,
    SymbolCategory,
};
use archkeel_facts::{Record, SymbolFact};
use std::collections::BTreeMap;

fn visibility(name: &str) -> VisibilityDetail {
    VisibilityDetail {
        kind: if name.starts_with('_') {
            "private"
        } else {
            "public"
        }
        .into(),
        basis: "language".into(),
        spelling: name.into(),
    }
}

fn identity(prefix: &str, path: &str, name: &str, site: &Span) -> String {
    stable_id(
        prefix,
        &[
            Part::Text(path),
            Part::Text(name),
            Part::Number(i64::try_from(site.line).unwrap_or(i64::MAX)),
            Part::Number(i64::try_from(site.column).unwrap_or(i64::MAX)),
        ],
    )
}

/// The library that owns the source `at`: itself, the owner of a part, or none for a source
/// without a proven module.
pub(crate) fn library_of(index: &Index<'_>, owners: &Owners, at: usize) -> Option<usize> {
    match index.kinds[at] {
        Kind::Library => Some(at),
        Kind::Part => owners.get(&at).copied(),
        Kind::Unknown => None,
    }
}

pub(crate) fn records(
    index: &Index<'_>,
    owners: &Owners,
    gaps: &mut Gaps,
) -> Vec<Record<SymbolFact>> {
    let mut counts = BTreeMap::<(usize, &str), usize>::new();
    let owner = |at: usize| library_of(index, owners, at);
    for (at, definitions) in index.declarations.iter().enumerate() {
        if let Some(library) = owner(at) {
            for definition in definitions {
                *counts.entry((library, &definition.name)).or_default() += 1;
            }
        }
    }
    let mut records = Vec::new();
    for (at, definitions) in index.declarations.iter().enumerate() {
        let Some(library) = owner(at) else { continue };
        let source = &index.sources[at];
        let module = &index.sources[library].module;
        for definition in definitions {
            let qualified = format!("{module}.{}", definition.name);
            let unique = counts.get(&(library, definition.name.as_str())) == Some(&1);
            let cited = crate::records::cite(&mut gaps.evidence, source, &definition.site);
            if !unique {
                gaps.plain(
                    (&source.rel_path, definition.site.line),
                    ExceptionName::UnsupportedDeclaration,
                    "duplicate Dart declaration identity",
                    Some(cited.clone()),
                );
            }
            let header = Declared {
                module: ModuleName::new(module),
                package: PackageName::new(package_of(module)),
                name: definition.name.clone(),
                qualified_name: qualified.clone(),
                parent: None,
                lexical_parent_id: None,
                unique: false,
                visibility: visibility(&definition.name),
            };
            let id = FactId::new(identity(
                "DARTDEF",
                &source.rel_path,
                &qualified,
                &definition.site,
            ));
            let methods = match &definition.body {
                DeclarationBody::Class { methods, .. } => {
                    method_records(methods, source, (&header, &id), gaps)
                }
                DeclarationBody::FunctionAlias | DeclarationBody::Function => Vec::new(),
            };
            let method_ids: Vec<FactId> = methods.iter().map(|row| row.id.clone()).collect();
            let data = symbol(&definition.body, header, source, &method_ids, gaps);
            records.push(Record {
                id,
                evidence_class: EvidenceClass::Fact,
                area: Area::Source,
                title: format!("{qualified} declaration"),
                subjects: vec![qualified],
                evidence_ids: vec![EvidenceId::new(cited)],
                fact_ids: Vec::new(),
                data,
            });
            records.extend(methods);
        }
    }
    records.sort_by(|a, b| a.fact_id().as_str().cmp(b.fact_id().as_str()));
    records
}

/// The method records of one class-like: `parent` is its header and its id (AD-2883).
fn method_records(
    methods: &[Method],
    source: &crate::discover::Source,
    (parent, parent_id): (&Declared, &FactId),
    gaps: &mut Gaps,
) -> Vec<Record<SymbolFact>> {
    let mut counts = BTreeMap::<&str, usize>::new();
    for method in methods {
        *counts.entry(&method.name).or_default() += 1;
    }
    let mut records = Vec::new();
    for method in methods {
        let qualified = format!("{}.{}", parent.qualified_name, method.name);
        let cited = crate::records::cite(&mut gaps.evidence, source, &method.site);
        if counts
            .get(method.name.as_str())
            .copied()
            .unwrap_or_default()
            > 1
        {
            gaps.plain(
                (&source.rel_path, method.site.line),
                ExceptionName::UnsupportedDeclaration,
                "duplicate Dart method identity",
                Some(cited.clone()),
            );
        }
        let header = Declared {
            name: method.name.clone(),
            qualified_name: qualified.clone(),
            parent: Some(parent.qualified_name.clone()),
            lexical_parent_id: Some(parent_id.clone()),
            visibility: visibility(&method.name),
            ..parent.clone()
        };
        let kind = if method.is_static {
            MethodKind::Static
        } else {
            MethodKind::Instance
        };
        let mut data = CallableData::declared(header, Some(kind));
        data.source_file = Some(source.rel_path.clone());
        // Dart dispatches an instance call at run time: no member binding is static.
        data.source_member_binding_static = Some(false);
        records.push(Record {
            id: FactId::new(identity(
                "DARTDEF",
                &source.rel_path,
                &qualified,
                &method.site,
            )),
            evidence_class: EvidenceClass::Fact,
            area: Area::Source,
            title: format!("{qualified} declaration"),
            subjects: vec![qualified],
            evidence_ids: vec![EvidenceId::new(cited)],
            fact_ids: Vec::new(),
            data: SymbolFact::Method(data),
        });
    }
    records
}

fn symbol(
    body: &DeclarationBody,
    header: Declared,
    source: &crate::discover::Source,
    method_ids: &[FactId],
    gaps: &mut Gaps,
) -> SymbolFact {
    let qualified = header.qualified_name.clone();
    let qualified = qualified.as_str();
    match body {
        DeclarationBody::Function => {
            let mut data = CallableData::declared(header, None);
            data.source_file = Some(source.rel_path.clone());
            SymbolFact::Function(data)
        }
        DeclarationBody::FunctionAlias => SymbolFact::TypeAlias(ValueData::declared(
            header,
            Some(SymbolCategory::TypeAlias),
            Some(source.rel_path.clone()),
        )),
        DeclarationBody::Class {
            kind,
            enum_members,
            fields,
            methods: _,
        } => {
            let mut data = ClassData::declared(header, *kind);
            data.source_file = Some(source.rel_path.clone());
            data.class_header_static = false;
            data.source_member_binding_static = false;
            let attributes = field_records(fields, source, qualified, gaps);
            let ids: Vec<FactId> = attributes
                .iter()
                .map(|field| field.definition_id.clone())
                .collect();
            if *kind == ClassKind::Enum {
                data.enum_members = Some(enum_members.clone());
            }
            data.attribute_declarations = attributes;
            data.member_inventories = [MemberKind::Attribute, MemberKind::Method]
                .into_iter()
                .map(|kind| MemberInventory {
                    definition_ids: if kind == MemberKind::Attribute {
                        ids.clone()
                    } else {
                        method_ids.to_vec()
                    },
                    kind,
                    reason: Some("Dart member inventory is incomplete".into()),
                    listed: None,
                    schema_version: "1.0.0".into(),
                    status: InventoryStatus::Partial,
                })
                .collect();
            SymbolFact::Class(data)
        }
    }
}

fn field_records(
    fields: &[(String, Span)],
    source: &crate::discover::Source,
    qualified: &str,
    gaps: &mut Gaps,
) -> Vec<AttributeDeclaration> {
    let mut attributes = Vec::new();
    let mut field_counts = BTreeMap::<&str, usize>::new();
    for (name, _) in fields {
        *field_counts.entry(name).or_default() += 1;
    }
    for (name, site) in fields {
        if field_counts.get(name.as_str()).copied().unwrap_or_default() > 1 {
            let evidence = crate::records::cite(&mut gaps.evidence, source, site);
            gaps.plain(
                (&source.rel_path, site.line),
                ExceptionName::UnsupportedDeclaration,
                "duplicate Dart field identity",
                Some(evidence),
            );
        }
        let field_id = identity(
            "DARTFLD",
            &source.rel_path,
            &format!("{qualified}.{name}"),
            site,
        );
        let evidence = crate::records::cite(&mut gaps.evidence, source, site);
        attributes.push(AttributeDeclaration {
            shape: None,
            annotation: None,
            constant: Nullable::Absent,
            decorator_evidence_ids: None,
            decorators: None,
            definition_id: FactId::new(field_id),
            evidence_ids: vec![EvidenceId::new(evidence)],
            inferred_builtin_type: None,
            literal_value: None,
            name: name.clone(),
            is_static: None,
            visibility: visibility(name),
        });
    }
    attributes
}
