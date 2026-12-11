// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Explicit declarations in the already parsed Dart tree.

use crate::syntax::Span;
use crate::tree::{named_children, Source};
use tree_sitter::Node;

pub(crate) struct Declaration {
    pub name: String,
    pub site: Span,
    pub is_enum: bool,
    pub enum_members: Vec<String>,
    pub fields: Vec<(String, Span)>,
}

pub(crate) fn declarations(root: Node<'_>, source: &Source<'_>) -> Vec<Declaration> {
    named_children(root)
        .into_iter()
        .filter_map(|node| {
            let is_enum = match node.kind() {
                "class_definition" => false,
                "enum_declaration" => true,
                _ => return None,
            };
            let name_node = node.child_by_field_name("name")?;
            let name = source.text(name_node);
            let body = node.child_by_field_name("body")?;
            let mut fields = Vec::new();
            let mut enum_members = Vec::new();
            for member in named_children(body) {
                if member.kind() == "enum_constant" {
                    if let Some(name) = member.child_by_field_name("name") {
                        enum_members.push(source.text(name));
                        fields.push((source.text(name), source.span(name)));
                    }
                } else if member.kind() == "declaration" {
                    for list in named_children(member) {
                        match list.kind() {
                            "initialized_identifier_list" | "static_final_declaration_list" => {
                                for entry in named_children(list) {
                                    if let Some(name) = named_children(entry)
                                        .into_iter()
                                        .find(|n| n.kind() == "identifier")
                                    {
                                        fields.push((source.text(name), source.span(name)));
                                    }
                                }
                            }
                            "identifier_list" => {
                                for name in named_children(list)
                                    .into_iter()
                                    .filter(|n| n.kind() == "identifier")
                                {
                                    fields.push((source.text(name), source.span(name)));
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            Some(Declaration {
                name,
                site: source.span(name_node),
                is_enum,
                enum_members,
                fields,
            })
        })
        .collect()
}

use crate::import_survey::index::{Index, Kind, Owners};
use crate::import_survey::names::Gaps;
use archkeel_facts::data::{ClassData, Declared};
use archkeel_facts::identity::{package_of, stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName, PackageName};
use archkeel_facts::nested::{AttributeDeclaration, MemberInventory, VisibilityDetail};
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::{
    Area, ClassKind, EvidenceClass, ExceptionName, InventoryStatus, MemberKind,
};
use archkeel_facts::{Record, SymbolFact};
pub(crate) fn unsupported(root: Node<'_>, source: &Source<'_>) -> Vec<Span> {
    named_children(root)
        .into_iter()
        .filter(|node| match node.kind() {
            "mixin_declaration"
            | "extension_declaration"
            | "extension_type_declaration"
            | "type_alias" => true,
            "class_definition" | "enum_declaration" => {
                node.child_by_field_name("name").is_none()
                    || node.child_by_field_name("body").is_none()
            }
            _ => false,
        })
        .map(|node| source.span(node))
        .collect()
}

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

pub(crate) fn records(
    index: &Index<'_>,
    owners: &Owners,
    gaps: &mut Gaps,
) -> Vec<Record<SymbolFact>> {
    let mut counts = BTreeMap::<(usize, &str), usize>::new();
    let owner = |at: usize| match index.kinds[at] {
        Kind::Library => Some(at),
        Kind::Part => owners.get(&at).copied(),
        Kind::Unknown => None,
    };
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
                unique,
                visibility: visibility(&definition.name),
            };
            let mut data = ClassData::declared(
                header,
                if definition.is_enum {
                    ClassKind::Enum
                } else {
                    ClassKind::Class
                },
            );
            data.source_file = Some(source.rel_path.clone());
            data.class_header_static = false;
            data.source_binding_unique = false;
            data.source_member_binding_static = false;
            let mut attributes = Vec::new();
            let mut field_counts = BTreeMap::<&str, usize>::new();
            for (name, _) in &definition.fields {
                *field_counts.entry(name).or_default() += 1;
            }
            for (name, site) in &definition.fields {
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
            let ids: Vec<FactId> = attributes
                .iter()
                .map(|field| field.definition_id.clone())
                .collect();
            if definition.is_enum {
                data.enum_members = Some(definition.enum_members.clone());
            }
            data.attribute_declarations = attributes;
            data.member_inventories = [MemberKind::Attribute, MemberKind::Method]
                .into_iter()
                .map(|kind| MemberInventory {
                    definition_ids: if kind == MemberKind::Attribute {
                        ids.clone()
                    } else {
                        Vec::new()
                    },
                    kind,
                    reason: Some("Dart member inventory is incomplete".into()),
                    schema_version: "1.0.0".into(),
                    status: InventoryStatus::Partial,
                })
                .collect();
            records.push(Record {
                id: FactId::new(identity(
                    "DARTDEF",
                    &source.rel_path,
                    &qualified,
                    &definition.site,
                )),
                evidence_class: EvidenceClass::Fact,
                area: Area::Source,
                title: format!("{qualified} declaration"),
                subjects: vec![qualified],
                evidence_ids: vec![EvidenceId::new(cited)],
                fact_ids: Vec::new(),
                data: SymbolFact::Class(data),
            });
        }
    }
    records.sort_by(|a, b| a.id.as_str().cmp(b.id.as_str()));
    records
}
