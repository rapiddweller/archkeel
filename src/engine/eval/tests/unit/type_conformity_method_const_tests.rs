// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_contract::testing::{node, tree};
use archkeel_facts::data::{CallableData, ClassData, Declared, ValueData};
use archkeel_facts::envelope::{Profile, Reply};
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName, PackageName};
use archkeel_facts::nested::{AttributeDeclaration, Parameter};
use archkeel_facts::nullable::Nullable;
use archkeel_facts::sections::Section;
use archkeel_facts::vocab::{
    Area, ClassKind, EvidenceClass, InventoryStatus, MethodKind, SymbolCategory,
};
use archkeel_facts::{Record, SymbolFact};
use archkeel_model::{Graph, Model, Need, Needs, Producer, Settings, TrojanHorses};
use serde_json::{json, Value};

use super::{attr, class_record, header, rust_eval, vis};
use crate::evidence_scope_tests::{base_reply, CONTRACT_PATH};
use crate::rule_kind_tests::rule;
use crate::tree_tests::verdict;
use crate::window_approval::WindowApprovals;

fn make_method_and_const_symbols(
    syms: &mut Vec<Record<SymbolFact>>,
    const_ann: Option<&str>,
    assoc_ret: &str,
) {
    let mut owner = class_record(
        "DEF-Token",
        "Token",
        ClassKind::Class,
        vec![],
        None,
        InventoryStatus::Complete,
    );
    if let SymbolFact::Class(class) = &mut owner.data {
        class.member_inventories[1].definition_ids = ["DEF-open", "DEF-verify"]
            .into_iter()
            .map(FactId::new)
            .collect();
    }
    syms.push(owner);

    let method_header = |name| Declared {
        parent: Some("native.provider.Token".to_owned()),
        lexical_parent_id: Some(FactId::new("DEF-Token")),
        ..header(name, &format!("native.provider.Token.{name}"))
    };
    let mut open = CallableData::declared(method_header("open"), Some(MethodKind::Static));
    open.signature_complete = Some(true);
    open.returns = Some(assoc_ret.to_owned());
    open.returns_shape = Some(super::shape(assoc_ret));
    syms.push(Record {
        id: FactId::new("DEF-open"),
        evidence_class: EvidenceClass::Fact,
        area: Area::Source,
        title: "open".to_owned(),
        subjects: vec!["native.provider.Token.open".to_owned()],
        evidence_ids: vec![EvidenceId::new("EVD-FILE-lib")],
        fact_ids: Vec::new(),
        data: SymbolFact::Method(open),
    });

    let mut verify = CallableData::declared(method_header("verify"), Some(MethodKind::Instance));
    verify.signature_complete = Some(true);
    verify.receiver_parameter = Nullable::Value("self".to_owned());
    verify.parameters = vec![
        Parameter {
            name: "self".to_owned(),
            kind: "positional".to_owned(),
            annotation: None,
            annotation_evidence_id: None,
            position_evidence_id: None,
            default: None,
            default_known: true,
            omittable: Some(false),
            shape: None,
        },
        Parameter {
            name: "ok".to_owned(),
            kind: "positional".to_owned(),
            annotation: Some("bool".to_owned()),
            annotation_evidence_id: None,
            position_evidence_id: None,
            default: None,
            default_known: true,
            omittable: Some(false),
            shape: Some(super::shape("bool")),
        },
    ];
    verify.returns = Some("()".to_owned());
    verify.returns_shape = Some(super::shape("()"));
    syms.push(Record {
        id: FactId::new("DEF-verify"),
        evidence_class: EvidenceClass::Fact,
        area: Area::Source,
        title: "verify".to_owned(),
        subjects: vec!["native.provider.Token.verify".to_owned()],
        evidence_ids: vec![EvidenceId::new("EVD-FILE-lib")],
        fact_ids: Vec::new(),
        data: SymbolFact::Method(verify),
    });

    let mut cdata = ValueData::declared(
        header("LIMIT", "native.provider.LIMIT"),
        Some(SymbolCategory::Constant),
        None,
    );
    if let Some(ty) = const_ann {
        cdata.annotation = Nullable::Value(ty.to_owned());
        cdata.annotation_shape = Some(super::shape(ty));
    }
    syms.push(Record {
        id: FactId::new("DEF-LIMIT"),
        evidence_class: EvidenceClass::Fact,
        area: Area::Source,
        title: "LIMIT".to_owned(),
        subjects: vec!["native.provider.LIMIT".to_owned()],
        evidence_ids: vec![EvidenceId::new("EVD-FILE-lib")],
        fact_ids: Vec::new(),
        data: SymbolFact::Constant(cdata),
    });
}

#[test]
fn type_methods_and_associated_functions_and_constants_enforced() {
    let mut provider = node("provider");
    provider["types"] = json!([{
        "kind": "opaque",
        "name": "Token",
        "binding": "native.provider:Token",
        "methods": [
            {
                "name": "open",
                "binding": "native.provider.Token:open",
                "signature": {"parameters": [], "returns": "bool"}
            },
            {
                "name": "verify",
                "binding": "native.provider.Token:verify",
                "signature": {"parameters": [{"name": "ok", "type": "bool"}], "returns": "unit"}
            }
        ]
    }]);
    provider["constants"] = json!([{
        "name": "LIMIT",
        "binding": "native.provider:LIMIT",
        "type": "integer"
    }]);

    for (const_ann, ret, want) in [
        (Some("usize"), "bool", "PASS"),
        (Some("String"), "bool", "FAIL"),
        (Some("usize"), "i32", "FAIL"),
        (None, "bool", "UNKNOWN"),
    ] {
        assert_eq!(
            verdict(
                &rust_eval(provider.clone(), |s| {
                    make_method_and_const_symbols(s, const_ann, ret)
                }),
                "SIG"
            )
            .0,
            want
        );
    }
}

#[test]
fn constants_only_contract_is_selected_by_scope_receipt() {
    let mut provider = node("provider");
    provider["constants"] = json!([{
        "name": "LIMIT",
        "binding": "native.provider:LIMIT",
        "type": "integer"
    }]);

    let make_const = |ann: &str| {
        let mut cdata = ValueData::declared(
            header("LIMIT", "native.provider.LIMIT"),
            Some(SymbolCategory::Constant),
            None,
        );
        cdata.annotation = Nullable::Value(ann.to_owned());
        cdata.annotation_shape = Some(super::shape(ann));
        Record {
            id: FactId::new("DEF-LIMIT"),
            evidence_class: EvidenceClass::Fact,
            area: Area::Source,
            title: "LIMIT".to_owned(),
            subjects: vec!["native.provider.LIMIT".to_owned()],
            evidence_ids: vec![EvidenceId::new("EVD-FILE-lib")],
            fact_ids: Vec::new(),
            data: SymbolFact::Constant(cdata),
        }
    };

    assert_eq!(
        verdict(
            &rust_eval(provider.clone(), |s| s.push(make_const("usize"))),
            "SIG"
        ),
        ("PASS".to_owned(), None)
    );
    assert_eq!(
        verdict(&rust_eval(provider, |s| s.push(make_const("bool"))), "SIG").0,
        "FAIL"
    );
}

fn python_eval(
    provider_json: Value,
    build_symbols: impl FnOnce(&mut Vec<Record<SymbolFact>>),
) -> Vec<crate::Outcome> {
    let mut root = node("sys");
    root["rules"] = json!([rule("SIG", "signature_conformity", json!({}))]);
    let root_bytes = root.to_string().into_bytes();
    let built = tree(&[("", root), ("py/provider", provider_json)]).expect("tree");
    let mut reply: Reply = base_reply(
        Profile::Python,
        "py",
        &[(
            "FILE-lib",
            "py/provider/__init__.py",
            "pyapp.provider",
            "pyapp",
        )],
    );
    let mut symbols = Vec::new();
    build_symbols(&mut symbols);
    for section in &mut reply.facts.sections {
        if let Section::Symbols(list) = section {
            *list = symbols;
            break;
        }
    }
    let ingested = archkeel_admission::ingest_typed(reply).expect("python reply ingests");
    let settings = Settings::new(
        "pyapp".to_owned(),
        Some(Profile::Python.analysis_capabilities()),
        Vec::new(),
    )
    .with_roots(vec!["py".to_owned()])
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

fn py_header(name: &str, qualified: &str) -> Declared {
    Declared {
        module: ModuleName::new("pyapp.provider"),
        package: PackageName::new("pyapp"),
        name: name.to_owned(),
        qualified_name: qualified.to_owned(),
        parent: None,
        lexical_parent_id: None,
        unique: true,
        visibility: vis("public", name),
    }
}

fn py_class(
    id: &str,
    name: &str,
    kind: ClassKind,
    attrs: Vec<AttributeDeclaration>,
    enum_members: Option<Vec<String>>,
    status: InventoryStatus,
) -> Record<SymbolFact> {
    let mut rec = class_record(id, name, kind, attrs, enum_members, status);
    let qualified = format!("pyapp.provider.{name}");
    rec.title = qualified.clone();
    rec.subjects = vec![qualified.clone()];
    if let SymbolFact::Class(ref mut data) = rec.data {
        let mut replacement = ClassData::declared(py_header(name, &qualified), kind);
        replacement.member_inventories = std::mem::take(&mut data.member_inventories);
        replacement.attribute_declarations = std::mem::take(&mut data.attribute_declarations);
        replacement.enum_members = data.enum_members.take();
        *data = replacement;
    }
    rec
}

fn py_const(ann: Option<&str>) -> Record<SymbolFact> {
    let mut c = ValueData::declared(
        py_header("LIMIT", "pyapp.provider.LIMIT"),
        Some(SymbolCategory::Constant),
        None,
    );
    c.annotation_shape = ann.map(super::shape);
    c.annotation = ann
        .map(|s| Nullable::Value(s.to_owned()))
        .unwrap_or(Nullable::Absent);
    Record {
        id: FactId::new("DEF-LIMIT"),
        evidence_class: EvidenceClass::Fact,
        area: Area::Source,
        title: "LIMIT".into(),
        subjects: vec!["pyapp.provider.LIMIT".into()],
        evidence_ids: vec![EvidenceId::new("EVD-FILE-lib")],
        fact_ids: Vec::new(),
        data: SymbolFact::Constant(c),
    }
}

#[test]
fn python_record_enum_constant_and_opaque_pass_fail_and_unknown() {
    let mut provider = node("provider");
    provider["types"] = json!([
        {"kind": "record", "name": "Order", "binding": "pyapp.provider:Order", "fields": [{"name": "total", "type": "integer"}]},
        {"kind": "enumeration", "name": "State", "binding": "pyapp.provider:State", "values": ["Open"]},
        {"kind": "opaque", "name": "Secret", "binding": "pyapp.provider:Secret"}
    ]);
    provider["constants"] =
        json!([{"name": "LIMIT", "binding": "pyapp.provider:LIMIT", "type": "integer"}]);

    let pass = python_eval(provider.clone(), |syms| {
        syms.push(py_class(
            "DEF-Order",
            "Order",
            ClassKind::Class,
            vec![attr("FLD-1", "total", "public", Some("int"))],
            None,
            InventoryStatus::Complete,
        ));
        syms.push(py_class(
            "DEF-State",
            "State",
            ClassKind::Enum,
            vec![attr("VAR-1", "Open", "public", None)],
            Some(vec!["Open".into()]),
            InventoryStatus::Complete,
        ));
        syms.push(py_class(
            "DEF-Secret",
            "Secret",
            ClassKind::Class,
            vec![attr("FLD-2", "_raw", "private", Some("str"))],
            None,
            InventoryStatus::Complete,
        ));
        syms.push(py_const(Some("int")));
    });
    assert_eq!(verdict(&pass, "SIG"), ("PASS".to_owned(), None));

    let fail = python_eval(provider.clone(), |syms| {
        syms.push(py_class(
            "DEF-Order",
            "Order",
            ClassKind::Class,
            vec![attr("FLD-1", "total", "public", Some("str"))],
            None,
            InventoryStatus::Complete,
        ));
        syms.push(py_class(
            "DEF-State",
            "State",
            ClassKind::Enum,
            vec![attr("VAR-1", "Open", "public", None)],
            Some(vec!["Open".into()]),
            InventoryStatus::Complete,
        ));
        syms.push(py_class(
            "DEF-Secret",
            "Secret",
            ClassKind::Class,
            vec![attr("FLD-2", "raw", "public", Some("str"))],
            None,
            InventoryStatus::Complete,
        ));
        syms.push(py_const(Some("str")));
    });
    assert_eq!(verdict(&fail, "SIG").0, "FAIL");

    let unknown = python_eval(provider, |syms| {
        syms.push(py_class(
            "DEF-Order",
            "Order",
            ClassKind::Class,
            vec![],
            None,
            InventoryStatus::Partial,
        ));
        syms.push(py_class(
            "DEF-State",
            "State",
            ClassKind::Enum,
            vec![],
            Some(vec!["Open".into()]),
            InventoryStatus::Partial,
        ));
        syms.push(py_class(
            "DEF-Secret",
            "Secret",
            ClassKind::Class,
            vec![],
            None,
            InventoryStatus::Complete,
        ));
        syms.push(py_const(None));
    });
    assert_eq!(verdict(&unknown, "SIG").0, "UNKNOWN");
}

#[test]
fn a_missing_declared_method_fails_only_with_a_complete_inventory() {
    let mut provider = node("provider");
    provider["types"] = json!([{
        "kind":"opaque","name":"Page","binding":"pyapp.provider:Page",
        "methods":[{"name":"read","binding":"pyapp.provider.Page:read",
                    "signature":{"parameters":[],"returns":"bool"}}]
    }]);
    for (complete, want) in [(true, "FAIL"), (false, "UNKNOWN")] {
        let out = python_eval(provider.clone(), |symbols| {
            let mut page = py_class(
                "DEF-Page",
                "Page",
                ClassKind::Class,
                vec![],
                None,
                InventoryStatus::Complete,
            );
            let SymbolFact::Class(data) = &mut page.data else {
                return;
            };
            if complete {
                let methods = data
                    .member_inventories
                    .iter_mut()
                    .find(|row| row.kind == archkeel_facts::vocab::MemberKind::Method)
                    .expect("method inventory");
                methods.status = InventoryStatus::Complete;
                methods.reason = None;
            }
            symbols.push(page);
        });
        assert_eq!(verdict(&out, "SIG").0, want);
    }
}
