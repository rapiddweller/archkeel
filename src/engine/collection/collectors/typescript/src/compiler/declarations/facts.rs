// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Build FACTS records from the compiler declarations and their checked locations.

use std::collections::HashMap;

use super::model::{
    Access, Binding, Citation, Declaration, Field, Members, Operation, Record as Kind, Shape,
};
use crate::records::Place;
use archkeel_facts::data::{CallableData, ClassData, Declared, ValueData};
use archkeel_facts::envelope::FileFact;
use archkeel_facts::identity::{Part, stable_id};
use archkeel_facts::ids::{EvidenceId, FactId};
use archkeel_facts::nested::{AttributeDeclaration, MemberInventory, Parameter, VisibilityDetail};
use archkeel_facts::nullable::Nullable;
use archkeel_facts::type_shape::{Binding as FactBinding, Family, TypeShape, Unproven};
use archkeel_facts::vocab::{
    Area, ClassKind, EvidenceClass, InventoryStatus, MemberKind, SymbolCategory,
};
use archkeel_facts::{Record, SymbolFact};

impl Citation {
    pub(super) fn span(&self) -> Option<&Place> {
        match self {
            Self::Span(place) => Some(place),
            Self::Line { .. } => None,
        }
    }

    pub(super) fn file(&self) -> &str {
        match self {
            Self::Span(place) => &place.file,
            Self::Line { file, .. } => file,
        }
    }

    pub(super) fn line(&self) -> i64 {
        match self {
            Self::Span(place) => place.line,
            Self::Line { line, .. } => *line,
        }
    }
}

impl Access {
    pub(super) fn detail(self) -> VisibilityDetail {
        let kind = match self {
            Self::Public => "public",
            Self::Private => "private",
            Self::Protected => "protected",
        };
        VisibilityDetail {
            basis: "declared".to_owned(),
            kind: kind.to_owned(),
            spelling: kind.to_owned(),
        }
    }
}

impl Declaration {
    pub(super) fn stated(&self) -> &Citation {
        self.alias_site.as_ref().unwrap_or(&self.declaration)
    }

    // A re-export names the definition. Its fields belong only to the defining module.
    pub(super) fn local_fields(&self) -> &[Field] {
        if self.alias {
            &[]
        } else {
            match &self.record {
                Kind::Class(m) | Kind::Enum(m) | Kind::Interface { members: m, .. } => {
                    m.fields.as_deref().unwrap_or_default()
                }
                _ => &[],
            }
        }
    }
}

/// The id of a declaration: its module, its qualified name and the place of its declaration.
pub(super) fn identity(module: &str, qualified: &str, place: &Citation) -> FactId {
    FactId::new(stable_id(
        "TSDEF",
        &[
            Part::Text(module),
            Part::Text(qualified),
            Part::Number(place.line()),
            Part::Number(place.span().map_or(0, |p| p.column)),
        ],
    ))
}

/// The id of an interface field: a symbol of its own that the member inventory of the interface lists.
fn field_identity(module: &str, qualified: &str, field: &Field) -> FactId {
    identity(
        module,
        &format!("{qualified}.{}", field.name),
        &field.declaration,
    )
}

/// A type shape of the provider with its definition places replaced by the ids of this scan. A
/// place that no declaration of the scan holds stays unproven.
pub(super) type Shapes = HashMap<(String, i64, String), Option<FactId>>;

fn linked(binding: &Binding, ids: &Shapes) -> FactBinding {
    match binding {
        Binding::Defined { target, definition } => {
            let key = (
                definition.file().to_owned(),
                definition.line(),
                target.rsplit('#').next().unwrap_or(target).to_owned(),
            );
            match ids.get(&key) {
                Some(Some(id)) => FactBinding::Defined {
                    target: target.clone(),
                    definition_id: Some(id.clone()),
                },
                _ => FactBinding::Unproven {
                    cause: Unproven::MissingDefinition,
                },
            }
        }
        Binding::Builtin { target } => FactBinding::Builtin {
            target: (*target).to_owned(),
        },
        Binding::Imported { target } => FactBinding::Imported {
            target: target.clone(),
        },
        Binding::Unproven { cause } => FactBinding::Unproven { cause: *cause },
    }
}

fn shape_of(shape: &Shape, ids: &Shapes) -> TypeShape {
    let child = |s| shape_of(s, ids);
    match shape {
        Shape::Nothing => TypeShape::Nothing {},
        Shape::Primitive { text, name } => TypeShape::Primitive {
            text: text.clone(),
            name: match *name {
                "boolean" => "bool",
                "string" => "text",
                "number" => "numeric",
                "void" => "unit",
                other => other,
            }
            .to_owned(),
        },
        Shape::Dynamic { text, name } => TypeShape::Dynamic {
            text: text.clone(),
            name: (*name).to_owned(),
        },
        Shape::Literal { text, plain } => TypeShape::Literal {
            text: text.clone(),
            plain: *plain,
        },
        Shape::Union { text, arms } => TypeShape::Union {
            text: text.clone(),
            arms: arms.iter().map(child).collect(),
        },
        Shape::Collection {
            text,
            family,
            args,
            open_end,
            name,
        } => TypeShape::Collection {
            text: text.clone(),
            family: *family,
            name: match family {
                Family::Sequence if matches!(*name, "Set" | "ReadonlySet") => "set",
                Family::Sequence => "list",
                Family::Mapping => "map",
                Family::Tuple => "tuple",
            }
            .to_owned(),
            args: args.iter().map(child).collect(),
            open_end: *open_end,
        },
        Shape::Named {
            text,
            binding: Binding::Builtin {
                target: "Uint8Array",
            },
        } => TypeShape::Primitive {
            text: text.clone(),
            name: "bytes".to_owned(),
        },
        Shape::Named { text, binding } => TypeShape::Named {
            text: text.clone(),
            binding: linked(binding, ids),
        },
        Shape::Applied { text, head, args } => TypeShape::Applied {
            text: text.clone(),
            head: Box::new(if let Some((text, _)) = promise(shape) {
                TypeShape::Named {
                    text: text.to_owned(),
                    binding: FactBinding::Builtin {
                        target: "future".to_owned(),
                    },
                }
            } else {
                child(head)
            }),
            args: args.iter().map(child).collect(),
        },
    }
}

fn promise(shape: &Shape) -> Option<(&str, &Shape)> {
    let Shape::Applied { head, args, .. } = shape else {
        return None;
    };
    match (&**head, args.as_slice()) {
        (
            Shape::Named {
                text,
                binding: Binding::Builtin { target: "Promise" },
            },
            [inner],
        ) => Some((text, inner)),
        _ => None,
    }
}

fn return_shape(shape: &Shape, is_async: bool, ids: &Shapes) -> Option<TypeShape> {
    let result = if is_async { promise(shape)?.1 } else { shape };
    Some(shape_of(result, ids))
}

pub(super) fn fact(
    declaration: &Declaration,
    header: Declared,
    evidence: &archkeel_facts::ids::EvidenceId,
    methods: &[FactId],
    ids: &Shapes,
) -> SymbolFact {
    if declaration.alias {
        let mut value = ValueData::declared(header, None, None);
        value.alias = Some(format!(
            "{}#{}",
            declaration.declaration.file(),
            declaration.declared_name
        ));
        return SymbolFact::Alias(value);
    }
    match &declaration.record {
        Kind::Function(op) | Kind::Method(op) => callable(declaration, op, header, ids),
        Kind::Interface { members, .. } => {
            class_like(members, ClassKind::Protocol, header, evidence, methods, ids)
        }
        Kind::Class(members) => {
            class_like(members, ClassKind::Class, header, evidence, methods, ids)
        }
        Kind::Enum(members) => class_like(members, ClassKind::Enum, header, evidence, methods, ids),
        Kind::TypeAlias { written, .. } => {
            let mut value = ValueData::declared(header, Some(SymbolCategory::TypeAlias), None);
            value.alias = Some(written.clone());
            SymbolFact::TypeAlias(value)
        }
        Kind::Const { written, shape } => {
            let mut value = ValueData::declared(header, Some(SymbolCategory::Constant), None);
            value.annotation = written.clone().map_or(Nullable::Null, Nullable::Value);
            value.annotation_shape = shape.as_ref().map(|s| shape_of(s, ids));
            SymbolFact::Constant(value)
        }
    }
}

/// The fact of an exported function: written parameter and return types as shapes.
fn callable(
    declaration: &Declaration,
    operation: &Operation,
    header: Declared,
    ids: &Shapes,
) -> SymbolFact {
    use archkeel_facts::vocab::MethodKind;
    let method = declaration.is_static.map(|yes| {
        if declaration.name == "constructor" {
            MethodKind::Constructor
        } else if yes {
            MethodKind::Static
        } else {
            MethodKind::Instance
        }
    });
    let mut call = CallableData::declared(header, method);
    if operation
        .parameters
        .first()
        .is_some_and(|p| p.name == "this")
    {
        call.receiver_parameter = Nullable::Value("this".to_owned());
    } else if matches!(method, Some(MethodKind::Instance | MethodKind::Constructor)) {
        call.receiver_parameter = Nullable::Null;
    }
    call.is_test = declaration.is_test;
    call.body_end_line = declaration.declaration.span().map(|p| p.end_line);
    call.is_async = operation.is_async.then_some(true);
    call.signature_complete = Some(operation.signature_complete);
    call.parameters = operation
        .parameters
        .iter()
        .map(|parameter| Parameter {
            name: parameter.name.clone(),
            kind: if parameter.rest {
                "varargs"
            } else {
                "positional"
            }
            .to_owned(),
            annotation: parameter.written.clone(),
            annotation_evidence_id: None,
            position_evidence_id: None,
            default: parameter.default.clone(),
            default_known: true,
            shape: parameter.shape.as_ref().map(|s| shape_of(s, ids)),
        })
        .collect();
    call.returns = operation.returns.written.clone();
    call.returns_shape = operation
        .returns
        .shape
        .as_ref()
        .and_then(|s| return_shape(s, operation.is_async, ids));
    if method.is_some() {
        SymbolFact::Method(call)
    } else {
        SymbolFact::Function(call)
    }
}

/// The fact of an interface, class or enum, with its fields and the partial member receipts.
fn class_like(
    declaration: &Members,
    kind: ClassKind,
    header: Declared,
    evidence: &archkeel_facts::ids::EvidenceId,
    methods: &[FactId],
    ids: &Shapes,
) -> SymbolFact {
    let visibility = header.visibility.clone();
    let module = header.module.as_str().to_owned();
    let qualified = header.qualified_name.clone();
    let mut class = ClassData::declared(header, kind);
    let field_ids: Vec<FactId> = declaration
        .fields
        .iter()
        .flatten()
        .map(|field| field_identity(&module, &qualified, field))
        .collect();
    if kind == ClassKind::Enum {
        class.enum_members = declaration
            .fields
            .as_ref()
            .map(|fields| fields.iter().map(|field| field.name.clone()).collect());
    }
    let receipt = |kind, ids, complete| {
        let exact = complete == Some(true);
        MemberInventory {
            definition_ids: ids,
            kind,
            reason: (!exact).then(|| "TypeScript member inventory is partial".to_owned()),
            schema_version: "1.0.0".to_owned(),
            status: if exact {
                InventoryStatus::Complete
            } else {
                InventoryStatus::Partial
            },
        }
    };
    class.member_inventories = vec![
        receipt(
            MemberKind::Attribute,
            field_ids.clone(),
            declaration.fields_complete,
        ),
        receipt(
            MemberKind::Method,
            methods.to_vec(),
            declaration.methods_complete,
        ),
    ];
    class.attribute_declarations = declaration
        .fields
        .iter()
        .flatten()
        .zip(&field_ids)
        .map(|(field, field_id)| AttributeDeclaration {
            annotation: field.written.clone(),
            shape: field.shape.as_ref().map(|s| shape_of(s, ids)),
            constant: Nullable::Absent,
            decorator_evidence_ids: None,
            decorators: None,
            definition_id: field_id.clone(),
            evidence_ids: vec![evidence.clone()],
            inferred_builtin_type: None,
            literal_value: None,
            name: field.name.clone(),
            is_static: field.is_static,
            visibility: field
                .visibility
                .map_or_else(|| visibility.clone(), Access::detail),
        })
        .collect();
    SymbolFact::Class(class)
}

/// The attribute record of one interface field.
pub(super) fn field_record(
    (file, qualified, owner): (&FileFact, &str, &FactId),
    field: &Field,
    evidence_id: EvidenceId,
    ids: &Shapes,
) -> Record<SymbolFact> {
    let field_name = format!("{qualified}.{}", field.name);
    let mut value = ValueData::declared(
        Declared {
            module: file.module.clone(),
            package: file.package.clone(),
            name: field.name.clone(),
            qualified_name: field_name.clone(),
            parent: Some(qualified.to_owned()),
            lexical_parent_id: Some(owner.clone()),
            unique: true,
            visibility: field.visibility.map_or_else(
                || VisibilityDetail {
                    basis: "declared".to_owned(),
                    kind: "public".to_owned(),
                    spelling: "export".to_owned(),
                },
                |access| access.detail(),
            ),
        },
        None,
        None,
    );
    value.annotation = field
        .written
        .clone()
        .map_or(Nullable::Null, Nullable::Value);
    value.annotation_shape = field.shape.as_ref().map(|s| shape_of(s, ids));
    Record {
        id: field_identity(file.module.as_str(), qualified, field),
        evidence_class: EvidenceClass::Fact,
        area: Area::Source,
        title: format!("{field_name} declaration"),
        subjects: vec![field_name],
        evidence_ids: vec![evidence_id],
        fact_ids: Vec::new(),
        data: SymbolFact::Attribute(value),
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/compiler/declarations/facts_tests.rs"]
mod tests;
