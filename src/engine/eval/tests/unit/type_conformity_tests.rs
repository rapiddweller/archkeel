// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_contract::testing::{node, tree};
use archkeel_facts::data::{ClassData, Declared};
use archkeel_facts::envelope::{Profile, Reply};
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName, PackageName};
use archkeel_facts::nested::{AttributeDeclaration, MemberInventory, VisibilityDetail};
use archkeel_facts::nullable::Nullable;
use archkeel_facts::sections::Section;
use archkeel_facts::type_shape::{Family, TypeShape};
use archkeel_facts::vocab::{Area, ClassKind, EvidenceClass, InventoryStatus};
use archkeel_facts::{Record, SymbolFact};
use archkeel_model::{Graph, Model, Need, Needs, Producer, Settings, TrojanHorses};
use serde_json::{json, Value};

use crate::evidence_scope_tests::{base_reply, CONTRACT_PATH};
use crate::rule_kind_tests::rule;
use crate::tree_tests::verdict;
use crate::window_approval::WindowApprovals;

#[path = "type_conformity_method_const_tests.rs"]
mod method_const_tests;

#[path = "selected_record_tests.rs"]
mod selected_record_tests;

pub(super) fn rust_eval(
    provider_json: Value,
    build_symbols: impl FnOnce(&mut Vec<Record<SymbolFact>>),
) -> Vec<crate::Outcome> {
    let mut root = node("sys");
    root["rules"] = json!([rule("SIG", "signature_conformity", json!({}))]);
    let root_bytes = root.to_string().into_bytes();
    let built = tree(&[("", root), ("crates/provider", provider_json)]).expect("tree");
    let files = [(
        "FILE-lib",
        "crates/provider/src/lib.rs",
        "native.provider",
        "native",
    )];
    let mut reply: Reply = base_reply(Profile::Rust, "crates", &files);
    let mut symbols = Vec::new();
    build_symbols(&mut symbols);
    if let Some(Section::Symbols(list)) = reply
        .facts
        .sections
        .iter_mut()
        .find(|s| matches!(s, Section::Symbols(_)))
    {
        *list = symbols;
    } else {
        reply.facts.sections.push(Section::Symbols(symbols));
    }
    let ingested = archkeel_admission::ingest_typed(reply).expect("rust reply ingests");
    let settings = Settings::new(
        "native".to_owned(),
        Some(Profile::Rust.analysis_capabilities()),
        Vec::new(),
    )
    .with_roots(vec!["crates".to_owned()])
    .with_producer(Producer::Trusted)
    .with_contract_source(CONTRACT_PATH, &root_bytes);
    let graph = Graph::derive_for(
        &ingested,
        settings,
        &Needs::from_reasons([Need::SignatureConformity]),
        TrojanHorses::default(),
    )
    .expect("graph");
    let model = Model::of_directories(built.comparison(), graph, None)
        .map_err(|r| r.1)
        .expect("model");
    let scope = crate::proof::Scope::of(&model);
    crate::evaluate_scanned(&model, None, None, &WindowApprovals::default(), &scope)
}

pub(super) fn vis(kind: &str, name: &str) -> VisibilityDetail {
    VisibilityDetail {
        basis: if kind == "public" {
            "declared"
        } else {
            "language"
        }
        .to_owned(),
        kind: kind.to_owned(),
        spelling: if kind == "public" {
            "pub".to_owned()
        } else {
            name.to_owned()
        },
    }
}

pub(super) fn header(name: &str, qualified: &str) -> Declared {
    Declared {
        module: ModuleName::new("native.provider"),
        package: PackageName::new("native"),
        name: name.to_owned(),
        qualified_name: qualified.to_owned(),
        parent: None,
        lexical_parent_id: None,
        unique: true,
        visibility: vis("public", name),
    }
}

fn shape(text: &str) -> TypeShape {
    let name = match text {
        "i64" | "i32" | "u64" | "usize" | "int" => "integer",
        "String" | "str" => "text",
        "bool" => "bool",
        "()" => "unit",
        _ => return TypeShape::Unannotated {},
    };
    TypeShape::Primitive {
        text: text.into(),
        name: name.into(),
    }
}

fn payload(text: &str, name: &str, args: Vec<TypeShape>) -> TypeShape {
    TypeShape::Collection {
        text: text.into(),
        family: Family::Tuple,
        name: name.into(),
        args,
        open_end: false,
    }
}

pub(super) fn attr(
    id: &str,
    name: &str,
    visibility: &str,
    annotation: Option<&str>,
) -> AttributeDeclaration {
    AttributeDeclaration {
        annotation: annotation.map(str::to_owned),
        shape: annotation.and_then(|text| match text {
            "(u64)" => Some(payload(text, "tuple", vec![shape("u64")])),
            "(String)" => Some(payload(text, "tuple", vec![shape("String")])),
            "{ x: i32, y: i32 }" => Some(payload(
                text,
                "record",
                ["x", "y"]
                    .map(|name| TypeShape::Annotated {
                        text: name.into(),
                        inner: Box::new(shape("i32")),
                    })
                    .into(),
            )),
            "Vec<u8>" => None,
            _ => Some(shape(text)),
        }),
        constant: Nullable::Absent,
        decorator_evidence_ids: None,
        decorators: None,
        definition_id: FactId::new(id),
        evidence_ids: vec![EvidenceId::new("EVD-FILE-lib")],
        inferred_builtin_type: None,
        literal_value: None,
        name: name.to_owned(),
        is_static: None,
        visibility: vis(visibility, name),
    }
}

pub(super) fn class_record(
    id: &str,
    name: &str,
    kind: ClassKind,
    attrs: Vec<AttributeDeclaration>,
    enum_members: Option<Vec<String>>,
    attr_status: InventoryStatus,
) -> Record<SymbolFact> {
    let qualified = format!("native.provider.{name}");
    let mut data = ClassData::declared(header(name, &qualified), kind);
    let ids: Vec<FactId> = attrs.iter().map(|a| a.definition_id.clone()).collect();
    data.member_inventories = vec![
        MemberInventory {
            definition_ids: ids,
            kind: archkeel_facts::vocab::MemberKind::Attribute,
            reason: (attr_status == InventoryStatus::Partial)
                .then(|| "Macro attribute prevents full field scan".to_owned()),
            listed: None,
            schema_version: "1.0.0".to_owned(),
            status: attr_status,
        },
        MemberInventory {
            definition_ids: Vec::new(),
            kind: archkeel_facts::vocab::MemberKind::Method,
            reason: Some("Cross-module impls are not read".to_owned()),
            listed: None,
            schema_version: "1.0.0".to_owned(),
            status: InventoryStatus::Partial,
        },
    ];
    data.attribute_declarations = attrs;
    if enum_members.is_some() {
        for field in &mut data.attribute_declarations {
            if field.annotation.is_none() {
                field.shape = Some(TypeShape::Nothing {});
            }
        }
    }
    data.enum_members = enum_members;
    Record {
        id: FactId::new(id),
        evidence_class: EvidenceClass::Fact,
        area: Area::Source,
        title: qualified.clone(),
        subjects: vec![qualified],
        evidence_ids: vec![EvidenceId::new("EVD-FILE-lib")],
        fact_ids: Vec::new(),
        data: SymbolFact::Class(data),
    }
}

#[test]
fn a_projection_does_not_check_field_shape_or_discharge_another_record() {
    let mut provider = node("provider");
    provider["types"] = json!([
        {"kind":"record","name":"Order","binding":"native.provider:Order","projection":[]},
        {"kind":"record","name":"Line","binding":"native.provider:Line","fields":[{"name":"amount","type":"integer"}]}
    ]);
    for (field, expected) in [("amount", "PASS"), ("other", "FAIL")] {
        let out = rust_eval(provider.clone(), |syms| {
            for (name, member) in [("Order", "added"), ("Line", field)] {
                syms.push(class_record(
                    &format!("DEF-{name}"),
                    name,
                    ClassKind::Class,
                    vec![attr(&format!("FLD-{name}"), member, "public", Some("i64"))],
                    None,
                    InventoryStatus::Complete,
                ));
            }
        });
        assert_eq!(verdict(&out, "SIG").0, expected);
    }
}

#[test]
fn a_projection_bound_to_an_enum_differs_in_kind() {
    let mut provider = node("provider");
    provider["types"] = json!([
        {"kind":"record","name":"Order","binding":"native.provider:Order","projection":[]}
    ]);
    let out = rust_eval(provider, |syms| {
        syms.push(class_record(
            "DEF-Order",
            "Order",
            ClassKind::Enum,
            vec![attr("VAR-1", "Open", "public", None)],
            Some(vec!["Open".into()]),
            InventoryStatus::Complete,
        ));
    });
    assert_eq!(verdict(&out, "SIG").0, "FAIL");
}

#[test]
fn record_fields_and_visibility_pass_fail_and_partial_unknown() {
    let mut provider = node("provider");
    provider["types"] = json!([{
        "kind": "record",
        "name": "Order",
        "binding": "native.provider:Order",
        "fields": [{"name": "total", "type": "integer"}]
    }]);

    let pass = rust_eval(provider.clone(), |syms| {
        syms.push(class_record(
            "DEF-Order",
            "Order",
            ClassKind::Class,
            vec![
                attr("FLD-1", "total", "public", Some("i64")),
                attr("FLD-2", "cache", "private", Some("Vec<u8>")),
            ],
            None,
            InventoryStatus::Complete,
        ));
    });
    assert_eq!(verdict(&pass, "SIG").0, "PASS");

    let fail = rust_eval(provider.clone(), |syms| {
        syms.push(class_record(
            "DEF-Order",
            "Order",
            ClassKind::Class,
            vec![
                attr("FLD-1", "total", "private", Some("String")),
                attr("FLD-2", "leaked", "public", Some("bool")),
            ],
            None,
            InventoryStatus::Complete,
        ));
    });
    assert_eq!(verdict(&fail, "SIG").0, "FAIL");

    let unknown = rust_eval(provider, |syms| {
        syms.push(class_record(
            "DEF-Order",
            "Order",
            ClassKind::Class,
            vec![attr("FLD-1", "total", "public", Some("i64"))],
            None,
            InventoryStatus::Partial,
        ));
    });
    assert_eq!(verdict(&unknown, "SIG").0, "UNKNOWN");
}

#[test]
fn enum_variants_plain_tuple_and_struct_pass_fail_and_unknown() {
    let mut provider = node("provider");
    provider["types"] = json!([{
        "kind": "enumeration",
        "name": "Event",
        "binding": "native.provider:Event",
        "values": [
            "Idle",
            {"name": "Tick", "fields": [{"name": "seq", "type": "integer"}]},
            {"name": "Move", "fields": [
                {"name": "x", "type": "integer"},
                {"name": "y", "type": "integer"}
            ]}
        ]
    }]);
    let names = Some(vec!["Idle".into(), "Tick".into(), "Move".into()]);

    let pass = rust_eval(provider.clone(), |syms| {
        syms.push(class_record(
            "DEF-Event",
            "Event",
            ClassKind::Enum,
            vec![
                attr("VAR-1", "Idle", "public", None),
                attr("VAR-2", "Tick", "public", Some("(u64)")),
                attr("VAR-3", "Move", "public", Some("{ x: i32, y: i32 }")),
            ],
            names.clone(),
            InventoryStatus::Complete,
        ));
    });
    assert_eq!(verdict(&pass, "SIG").0, "PASS");

    let fail = rust_eval(provider.clone(), |syms| {
        syms.push(class_record(
            "DEF-Event",
            "Event",
            ClassKind::Enum,
            vec![
                attr("VAR-1", "Idle", "public", None),
                attr("VAR-2", "Tick", "public", Some("(String)")),
                attr("VAR-3", "Move", "public", Some("{ x: i32, y: i32 }")),
                attr("VAR-4", "Extra", "public", None),
            ],
            Some(vec![
                "Idle".into(),
                "Tick".into(),
                "Move".into(),
                "Extra".into(),
            ]),
            InventoryStatus::Complete,
        ));
    });
    assert_eq!(verdict(&fail, "SIG").0, "FAIL");

    let unknown = rust_eval(provider, |syms| {
        syms.push(class_record(
            "DEF-Event",
            "Event",
            ClassKind::Enum,
            vec![attr("VAR-1", "Idle", "public", None)],
            Some(vec!["Idle".into()]),
            InventoryStatus::Partial,
        ));
    });
    assert_eq!(verdict(&unknown, "SIG").0, "UNKNOWN");
}

#[test]
fn opaque_type_forbids_public_fields_and_unknown_when_partial() {
    let mut provider = node("provider");
    provider["types"] = json!([{
        "kind": "opaque",
        "name": "Token",
        "binding": "native.provider:Token"
    }]);

    let pass = rust_eval(provider.clone(), |syms| {
        syms.push(class_record(
            "DEF-Token",
            "Token",
            ClassKind::Class,
            vec![attr("FLD-1", "raw", "private", Some("String"))],
            None,
            InventoryStatus::Complete,
        ));
    });
    assert_eq!(verdict(&pass, "SIG").0, "PASS");

    let fail = rust_eval(provider.clone(), |syms| {
        syms.push(class_record(
            "DEF-Token",
            "Token",
            ClassKind::Class,
            vec![attr("FLD-1", "raw", "public", Some("String"))],
            None,
            InventoryStatus::Complete,
        ));
    });
    assert_eq!(verdict(&fail, "SIG").0, "FAIL");

    let unknown = rust_eval(provider, |syms| {
        syms.push(class_record(
            "DEF-Token",
            "Token",
            ClassKind::Class,
            vec![],
            None,
            InventoryStatus::Partial,
        ));
    });
    assert_eq!(verdict(&unknown, "SIG").0, "UNKNOWN");
}
