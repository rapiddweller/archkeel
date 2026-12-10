// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_contract::testing::node;
use archkeel_facts::data::{CallableData, ValueData};
use archkeel_facts::ids::{EvidenceId, FactId};
use archkeel_facts::nested::Parameter;
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::{
    Area, ClassKind, EvidenceClass, InventoryStatus, MethodKind, SymbolCategory,
};
use archkeel_facts::{Record, SymbolFact};
use serde_json::json;

use super::{class_record, header, rust_eval};
use crate::tree_tests::verdict;

fn make_method_and_const_symbols(
    syms: &mut Vec<Record<SymbolFact>>,
    const_ann: Option<&str>,
    assoc_ret: &str,
) {
    syms.push(class_record(
        "DEF-Token",
        "Token",
        ClassKind::Class,
        vec![],
        None,
        InventoryStatus::Complete,
    ));

    let mut open = CallableData::declared(
        header("open", "native.provider.Token.open"),
        Some(MethodKind::Static),
    );
    open.signature_complete = Some(true);
    open.returns = Some(assoc_ret.to_owned());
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

    let mut verify = CallableData::declared(
        header("verify", "native.provider.Token.verify"),
        Some(MethodKind::Instance),
    );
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
            shape: None,
        },
    ];
    verify.returns = Some("()".to_owned());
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
    );
    if let Some(ty) = const_ann {
        cdata.annotation = Nullable::Value(ty.to_owned());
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
        );
        cdata.annotation = Nullable::Value(ann.to_owned());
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
