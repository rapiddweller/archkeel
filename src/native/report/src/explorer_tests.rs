// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_facts::data::{CallableData, ClassData, Declared, ImportData};
use archkeel_facts::vocab::Area;
use serde_json::{json, Value};

use super::*;

fn observed<D>(data: D) -> Record<D> {
    Record {
        id: FactId::new("definition"),
        evidence_class: EvidenceClass::Fact,
        area: Area::Source,
        title: String::new(),
        subjects: Vec::new(),
        evidence_ids: Vec::new(),
        fact_ids: Vec::new(),
        data,
    }
}

fn declaration(kind: &str, spelling: &str) -> Declared {
    Declared {
        module: ModuleName::new("sample"),
        package: PackageName::new("sample"),
        name: "item".into(),
        qualified_name: "sample.item".into(),
        parent: None,
        lexical_parent_id: None,
        unique: true,
        visibility: VisibilityDetail {
            kind: kind.into(),
            basis: "declared".into(),
            spelling: spelling.into(),
        },
    }
}

fn published_symbol(data: SymbolFact) -> Value {
    serde_json::to_value(symbol(&observed(data), &Files::new())).unwrap()
}

#[test]
fn publishes_written_rust_visibility() {
    let callable = CallableData::declared(declaration("package", "pub(crate)"), None);
    let published = published_symbol(SymbolFact::Function(callable));
    assert_eq!(
        published["visibility_detail"],
        json!({"kind": "package", "basis": "declared", "spelling": "pub(crate)"})
    );
    assert!(published.get("class_kind").is_none());
    assert!(published.get("enum_members").is_none());
    assert!(published.get("returns_shape").is_none());
}

#[test]
fn a_non_public_item_is_never_published_as_public() {
    for (kind, spelling) in [
        ("package", "pub(crate)"),
        ("private", ""),
        ("public", "pub"),
    ] {
        let callable = CallableData::declared(declaration(kind, spelling), None);
        let published = published_symbol(SymbolFact::Function(callable));
        assert_eq!(published["visibility_detail"]["kind"], kind);
    }
}

#[test]
fn publishes_rust_enum_members() {
    let mut class = ClassData::declared(declaration("public", "pub"), ClassKind::Enum);
    class.enum_members = Some(vec!["Ready".into(), "Busy".into()]);
    let published = published_symbol(SymbolFact::Class(class));
    assert_eq!(published["class_kind"], "enum");
    assert_eq!(published["enum_members"], json!(["Ready", "Busy"]));
}

#[test]
fn publishes_python_return_shape() {
    let mut callable = CallableData::declared(declaration("public", "item"), None);
    callable.returns_shape = Some(TypeShape::Primitive {
        text: "int".into(),
        name: "int".into(),
    });
    let published = published_symbol(SymbolFact::Function(callable));
    assert_eq!(
        published["returns_shape"],
        json!({"shape": "primitive", "text": "int", "name": "int"})
    );
    assert!(published.get("returns_error_index").is_none());
}

#[test]
fn publishes_the_producers_error_index() {
    let mut callable = CallableData::declared(declaration("public", "item"), None);
    callable.returns_shape = Some(
        serde_json::from_value(json!({
            "shape": "applied",
            "text": "Result<(), String>",
            "head": {"shape": "named", "text": "Result",
                "binding": {"binding": "imported", "target": "core::result::Result"}},
            "args": [
                {"shape": "nothing"},
                {"shape": "named", "text": "String",
                    "binding": {"binding": "imported", "target": "alloc::string::String"}}
            ]
        }))
        .unwrap(),
    );
    let unpublished = published_symbol(SymbolFact::Function(callable.clone()));
    assert!(unpublished.get("returns_error_index").is_none());

    callable.returns_error_index = Some(1);
    let published = published_symbol(SymbolFact::Function(callable));
    assert_eq!(published["returns_error_index"], 1);
}

#[test]
fn separates_signature_text_from_type_resolution() {
    let named = |text: &str, binding: Value| {
        serde_json::from_value::<TypeShape>(
            json!({"shape": "named", "text": text, "binding": binding}),
        )
        .unwrap()
    };
    let parameter = |name: &str, annotation: Option<&str>, shape: Option<TypeShape>| {
        serde_json::from_value(json!({
            "annotation": annotation, "default": null, "default_known": true,
            "kind": "positional", "name": name,
            "shape": shape.map(|shape| serde_json::to_value(shape).unwrap()),
        }))
        .unwrap()
    };
    let mut callable = CallableData::declared(declaration("public", "item"), None);
    // Text complete, but the shape of a written type is missing.
    callable.signature_complete = Some(true);
    callable.parameters = vec![parameter("value", Some("Model"), None)];
    let published = published_symbol(SymbolFact::Function(callable.clone()));
    assert_eq!(published["signature_complete"], true);
    assert_eq!(published["type_resolution"], "unpublished");

    // A generic parameter is unproven by design: the cause is published, not "hidden".
    let generic = json!({"binding": "unproven", "cause": "generic_parameter"});
    callable.parameters = vec![parameter("value", Some("T"), Some(named("T", generic)))];
    let published = published_symbol(SymbolFact::Function(callable.clone()));
    assert_eq!(published["type_resolution"], "partial");
    assert_eq!(
        published["parameters"][0]["shape"]["binding"]["cause"],
        "generic_parameter"
    );

    // The driver states a form that it does not carry (a const argument, a bound constraint, a
    // higher-ranked or outlives bound) as `unsupported_form` for the WHOLE type. This row is read
    // here and nowhere else: the signature is never `complete`. No rule of Model or Eval reads a
    // signature shape (signature conformity is held, S8), so the row has no effect on a verdict.
    let unsupported = json!({"binding": "unproven", "cause": "unsupported_form"});
    callable.parameters = vec![parameter(
        "items",
        Some("impl Iterator<Item: Into<u8>>"),
        Some(named("impl Iterator<Item: Into<u8>>", unsupported)),
    )];
    let published = published_symbol(SymbolFact::Function(callable.clone()));
    assert_eq!(published["type_resolution"], "partial");
    assert_eq!(
        published["parameters"][0]["shape"]["binding"]["cause"],
        "unsupported_form"
    );

    let defined = json!({"binding": "imported", "target": "alloc::string::String"});
    callable.parameters = vec![parameter(
        "value",
        Some("String"),
        Some(named("String", defined)),
    )];
    let published = published_symbol(SymbolFact::Function(callable.clone()));
    assert_eq!(published["type_resolution"], "complete");

    // The text is incomplete: nothing is said about resolution.
    callable.signature_complete = Some(false);
    let published = published_symbol(SymbolFact::Function(callable));
    assert_eq!(published["type_resolution"], "unpublished");
}

#[test]
fn publishes_only_supplied_import_route_fields() {
    let mut data = ImportData::statement();
    let empty = import(
        &observed(ImportFact::Import(data.clone())),
        None,
        &Files::new(),
    );
    data.reexport_chain = Some(vec!["sample.inner.item".into()]);
    data.route_complete = Some(false);
    data.published_as = Some("public_name".into());
    data.binding = Some("local_name".into());
    let full = import(&observed(ImportFact::Reexport(data)), None, &Files::new());
    let empty = serde_json::to_value(empty).unwrap();
    let full = serde_json::to_value(full).unwrap();
    for (field, expected) in [
        ("reexport_chain", json!(["sample.inner.item"])),
        ("route_complete", json!(false)),
        ("published_as", json!("public_name")),
        ("binding", json!("local_name")),
    ] {
        assert!(empty.get(field).is_none());
        assert_eq!(full[field], expected);
    }
}
