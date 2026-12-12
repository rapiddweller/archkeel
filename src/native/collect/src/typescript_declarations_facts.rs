// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The document of the TypeScript provider and its admission as Facts symbol records (AD-3420).

use std::collections::HashMap;

use archkeel_facts::data::{CallableData, ClassData, Declared, ValueData};
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::FactId;
use archkeel_facts::nested::{AttributeDeclaration, MemberInventory, Parameter};
use archkeel_facts::nullable::Nullable;
use archkeel_facts::type_shape::TypeShape;
use archkeel_facts::vocab::{ClassKind, InventoryStatus, MemberKind, SymbolCategory};
use archkeel_facts::SymbolFact;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
pub(crate) struct Document {
    pub(crate) provider: Option<Provider>,
    #[serde(default)]
    pub(crate) inputs: Vec<Input>,
    #[serde(default)]
    pub(crate) symbols: Vec<Declaration>,
    #[serde(default)]
    pub(crate) gaps: Vec<ProviderGap>,
}

#[derive(Deserialize)]
pub(crate) struct Provider {
    pub(crate) typescript: String,
    pub(crate) node: String,
    pub(crate) script_sha256: String,
    pub(crate) tsconfig_sha256: String,
    pub(crate) diagnostics: Option<std::collections::BTreeMap<String, u64>>,
}

#[derive(Deserialize)]
pub(crate) struct Input {
    pub(crate) path: String,
    pub(crate) sha256: String,
}

impl Input {
    /// Match the provider's byte order. Invalid text cannot establish a source location.
    pub(crate) fn source(&self, bytes: Vec<u8>) -> Result<String, String> {
        let invalid = || format!("invalid_source: {}", self.path);
        let little_endian = match bytes.as_slice() {
            [0xff, 0xfe, ..] => true,
            [0xfe, 0xff, ..] => false,
            _ => return String::from_utf8(bytes).map_err(|_| invalid()),
        };
        let (units, rest) = bytes[2..].as_chunks::<2>();
        if !rest.is_empty() {
            return Err(invalid());
        }
        let words = units.iter().map(|&pair| {
            if little_endian {
                u16::from_le_bytes(pair)
            } else {
                u16::from_be_bytes(pair)
            }
        });
        char::decode_utf16(words)
            .collect::<Result<String, _>>()
            .map_err(|_| invalid())
    }
}

#[derive(Clone, Deserialize)]
pub(crate) struct Place {
    pub(crate) file: String,
    pub(crate) line: i64,
}

#[derive(Deserialize)]
pub(crate) struct ProviderGap {
    pub(crate) cause: String,
    pub(crate) reason: String,
}

#[derive(Deserialize)]
pub(crate) struct Param {
    pub(crate) name: String,
    pub(crate) written: Option<String>,
    pub(crate) shape: Option<Value>,
    #[serde(default)]
    pub(crate) rest: bool,
    pub(crate) default: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct Returns {
    pub(crate) written: Option<String>,
    pub(crate) shape: Option<Value>,
}

#[derive(Deserialize)]
pub(crate) struct Field {
    pub(crate) name: String,
    pub(crate) written: Option<String>,
    pub(crate) declaration: Place,
}

#[derive(Deserialize)]
pub(crate) struct Declaration {
    pub(crate) module: String,
    pub(crate) kind: String,
    pub(crate) name: String,
    pub(crate) declared_name: String,
    pub(crate) declaration: Place,
    #[serde(default)]
    pub(crate) alias: bool,
    pub(crate) alias_site: Option<Place>,
    #[serde(rename = "async", default)]
    pub(crate) is_async: bool,
    #[serde(default)]
    pub(crate) parameters: Vec<Param>,
    pub(crate) returns: Option<Returns>,
    pub(crate) fields: Option<Vec<Field>>,
    pub(crate) written: Option<String>,
}

impl Declaration {
    pub(crate) fn stated(&self) -> &Place {
        self.alias_site.as_ref().unwrap_or(&self.declaration)
    }

    // A re-export names the definition. Its fields belong only to the defining module.
    pub(crate) fn local_fields(&self) -> &[Field] {
        if self.alias {
            &[]
        } else {
            self.fields.as_deref().unwrap_or_default()
        }
    }

    pub(crate) fn places(&self) -> impl Iterator<Item = &Place> {
        std::iter::once(self.stated())
            .chain(self.local_fields().iter().map(|field| &field.declaration))
    }
}

/// The id of a declaration: its module, its qualified name and the place of its declaration.
pub(crate) fn identity(module: &str, qualified: &str, place: &Place) -> FactId {
    FactId::new(stable_id(
        "TSDEF",
        &[
            Part::Text(module),
            Part::Text(qualified),
            Part::Number(place.line),
            Part::Number(0),
        ],
    ))
}

/// The id of an interface field: a symbol of its own that the member inventory of the interface lists.
pub(crate) fn field_identity(module: &str, qualified: &str, field: &Field) -> FactId {
    identity(
        module,
        &format!("{qualified}.{}", field.name),
        &field.declaration,
    )
}

/// A type shape of the provider with its definition places replaced by the ids of this scan. A
/// place that no declaration of the scan holds stays unproven.
pub(crate) fn linked(shape: &Value, ids: &HashMap<(String, i64, String), FactId>) -> Value {
    match shape {
        Value::Object(map) => {
            if let (Some(Value::String(binding)), Some(definition)) =
                (map.get("binding"), map.get("definition"))
            {
                if binding == "defined" {
                    let place = (
                        definition["file"].as_str().unwrap_or_default().to_owned(),
                        definition["line"].as_i64().unwrap_or(0),
                        map.get("target")
                            .and_then(Value::as_str)
                            .and_then(|target| target.rsplit('#').next())
                            .unwrap_or_default()
                            .to_owned(),
                    );
                    return match ids.get(&place) {
                        Some(id) => json!({
                            "binding": "defined",
                            "target": map["target"],
                            "definition_id": id.as_str(),
                        }),
                        None => json!({"binding": "unproven", "cause": "missing_definition"}),
                    };
                }
            }
            Value::Object(
                map.iter()
                    .map(|(key, value)| (key.clone(), linked(value, ids)))
                    .collect(),
            )
        }
        Value::Array(rows) => Value::Array(rows.iter().map(|row| linked(row, ids)).collect()),
        other => other.clone(),
    }
}

/// The shape tree of a written type. A tree that the Facts type does not accept is counted in
/// `unread`, never dropped without a trace.
pub(crate) fn shape_of(
    value: &Option<Value>,
    ids: &HashMap<(String, i64, String), FactId>,
    unread: &mut usize,
) -> Option<TypeShape> {
    let shape = value.as_ref()?;
    serde_json::from_value(linked(shape, ids))
        .map_err(|_| *unread += 1)
        .ok()
}

pub(crate) fn fact(
    declaration: &Declaration,
    header: Declared,
    evidence: &archkeel_facts::ids::EvidenceId,
    ids: &HashMap<(String, i64, String), FactId>,
    unread: &mut usize,
) -> Option<SymbolFact> {
    if declaration.alias {
        let mut value = ValueData::declared(header, None);
        value.alias = Some(format!(
            "{}#{}",
            declaration.declaration.file, declaration.declared_name
        ));
        return Some(SymbolFact::Alias(value));
    }
    match declaration.kind.as_str() {
        "function" => Some(callable(declaration, header, ids, unread)),
        "interface" | "class" | "enum" => Some(class_like(declaration, header, evidence)),
        "type_alias" => {
            let mut value = ValueData::declared(header, Some(SymbolCategory::TypeAlias));
            value.alias = declaration.written.clone();
            Some(SymbolFact::TypeAlias(value))
        }
        "const" => Some(SymbolFact::Constant(ValueData::declared(
            header,
            Some(SymbolCategory::Constant),
        ))),
        _ => None,
    }
}

/// The fact of an exported function: written parameter and return types as shapes.
fn callable(
    declaration: &Declaration,
    header: Declared,
    ids: &HashMap<(String, i64, String), FactId>,
    unread: &mut usize,
) -> SymbolFact {
    let mut call = CallableData::declared(header, None);
    call.is_async = declaration.is_async.then_some(true);
    let returns = declaration.returns.as_ref();
    let written = declaration
        .parameters
        .iter()
        .all(|parameter| parameter.written.is_some())
        && returns.is_some_and(|found| found.written.is_some());
    // The text is complete only when each type is written: an inferred type is not shown.
    call.signature_complete = Some(written);
    call.parameters = declaration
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
            shape: shape_of(&parameter.shape, ids, unread),
        })
        .collect();
    call.returns = returns.and_then(|found| found.written.clone());
    call.returns_shape = returns.and_then(|found| shape_of(&found.shape, ids, unread));
    SymbolFact::Function(call)
}

/// The fact of an interface, class or enum, with its fields and the partial member receipts.
fn class_like(
    declaration: &Declaration,
    header: Declared,
    evidence: &archkeel_facts::ids::EvidenceId,
) -> SymbolFact {
    let kind = match declaration.kind.as_str() {
        "interface" => ClassKind::Protocol,
        "enum" => ClassKind::Enum,
        _ => ClassKind::Class,
    };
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
    // Both receipts are partial: method and index signatures and the members of a class are
    // not read in this step.
    let receipt = |kind, ids: Vec<FactId>, reason: &str| MemberInventory {
        definition_ids: ids,
        kind,
        reason: Some(reason.to_owned()),
        schema_version: "1.0.0".to_owned(),
        status: InventoryStatus::Partial,
    };
    class.member_inventories = vec![
        receipt(
            MemberKind::Attribute,
            field_ids.clone(),
            "Method and index signatures are not read",
        ),
        receipt(
            MemberKind::Method,
            Vec::new(),
            "Members of a class are not read",
        ),
    ];
    class.attribute_declarations = declaration
        .fields
        .iter()
        .flatten()
        .zip(&field_ids)
        .map(|(field, field_id)| AttributeDeclaration {
            annotation: field.written.clone(),
            constant: Nullable::Absent,
            decorator_evidence_ids: None,
            decorators: None,
            definition_id: field_id.clone(),
            evidence_ids: vec![evidence.clone()],
            inferred_builtin_type: None,
            literal_value: None,
            name: field.name.clone(),
            is_static: None,
            visibility: visibility.clone(),
        })
        .collect();
    SymbolFact::Class(class)
}
