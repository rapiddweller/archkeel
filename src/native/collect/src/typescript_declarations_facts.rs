// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The document of the TypeScript provider and its admission as Facts symbol records (AD-3420).

use std::collections::HashMap;

use archkeel_facts::data::{CallableData, ClassData, Declared, ValueData};
use archkeel_facts::envelope::FileFact;
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId};
use archkeel_facts::nested::{AttributeDeclaration, MemberInventory, Parameter, VisibilityDetail};
use archkeel_facts::nullable::Nullable;
use archkeel_facts::type_shape::TypeShape;
use archkeel_facts::vocab::{
    Area, ClassKind, EvidenceClass, InventoryStatus, MemberKind, SymbolCategory,
};
use archkeel_facts::{Record, SymbolFact};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
pub(crate) struct Document {
    pub(crate) provider: Option<Provider>,
    pub(crate) calls: Option<Vec<Call>>,
    #[serde(default)]
    pub(crate) symbols: Vec<Declaration>,
    #[serde(default)]
    pub(crate) gaps: Vec<ProviderGap>,
}

#[derive(Deserialize)]
pub(crate) struct Provider {
    pub(crate) typescript: String,
    pub(crate) tsconfig_sha256: String,
    pub(crate) diagnostics: Option<std::collections::BTreeMap<String, u64>>,
}

#[derive(Deserialize)]
pub(crate) struct Call {
    pub(crate) caller: Place,
    pub(crate) import_site: Option<Place>,
    pub(crate) target: Option<Place>,
    pub(crate) site: Place,
    pub(crate) expression: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Hash)]
pub(crate) struct Place {
    pub(crate) file: String,
    pub(crate) line: i64,
    pub(crate) column: Option<i64>,
    pub(crate) end_line: Option<i64>,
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
    pub(crate) visibility: Option<Access>,
    pub(crate) is_static: Option<bool>,
    pub(crate) name: String,
    pub(crate) written: Option<String>,
    pub(crate) declaration: Place,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Access {
    Public,
    Private,
    Protected,
}

impl Access {
    pub(crate) fn detail(self) -> VisibilityDetail {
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

#[derive(Deserialize)]
pub(crate) struct Declaration {
    pub(crate) visibility: Option<Access>,
    pub(crate) signature_complete: Option<bool>,
    pub(crate) fields_complete: Option<bool>,
    pub(crate) methods_complete: Option<bool>,
    pub(crate) module: String,
    pub(crate) parent: Option<Place>,
    pub(crate) exported: Option<bool>,
    pub(crate) is_test: Option<bool>,
    pub(crate) is_static: Option<bool>,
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
}

/// The id of a declaration: its module, its qualified name and the place of its declaration.
pub(crate) fn identity(module: &str, qualified: &str, place: &Place) -> FactId {
    FactId::new(stable_id(
        "TSDEF",
        &[
            Part::Text(module),
            Part::Text(qualified),
            Part::Number(place.line),
            Part::Number(place.column.unwrap_or(0)),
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
    methods: &[FactId],
    ids: &HashMap<(String, i64, String), FactId>,
    unread: &mut usize,
) -> Option<SymbolFact> {
    if declaration.alias {
        let mut value = ValueData::declared(header, None, None);
        value.alias = Some(format!(
            "{}#{}",
            declaration.declaration.file, declaration.declared_name
        ));
        return Some(SymbolFact::Alias(value));
    }
    match declaration.kind.as_str() {
        "function" | "method" => Some(callable(declaration, header, ids, unread)),
        "interface" | "class" | "enum" => Some(class_like(declaration, header, evidence, methods)),
        "type_alias" => {
            let mut value = ValueData::declared(header, Some(SymbolCategory::TypeAlias), None);
            value.alias = declaration.written.clone();
            Some(SymbolFact::TypeAlias(value))
        }
        "const" => {
            let mut value = ValueData::declared(header, Some(SymbolCategory::Constant), None);
            value.annotation = declaration
                .written
                .clone()
                .map_or(Nullable::Null, Nullable::Value);
            Some(SymbolFact::Constant(value))
        }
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
    if matches!(method, Some(MethodKind::Instance | MethodKind::Constructor)) {
        call.receiver_parameter = Nullable::Value("this".to_owned());
    }
    call.is_test = declaration.is_test;
    call.body_end_line = declaration.declaration.end_line;
    call.is_async = declaration.is_async.then_some(true);
    let returns = declaration.returns.as_ref();
    call.signature_complete = declaration.signature_complete;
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
    if method.is_some() {
        SymbolFact::Method(call)
    } else {
        SymbolFact::Function(call)
    }
}

/// The fact of an interface, class or enum, with its fields and the partial member receipts.
fn class_like(
    declaration: &Declaration,
    header: Declared,
    evidence: &archkeel_facts::ids::EvidenceId,
    methods: &[FactId],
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
pub(crate) fn field_record(
    (file, qualified, owner): (&FileFact, &str, &FactId),
    field: &Field,
    evidence_id: EvidenceId,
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
