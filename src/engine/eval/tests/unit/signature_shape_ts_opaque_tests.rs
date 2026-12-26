// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_contract::testing::node;
use archkeel_facts::ids::{EvidenceId, FactId};
use archkeel_facts::nested::BaseDeclaration;
use archkeel_facts::vocab::{ClassKind, InheritanceKind, InventoryStatus, MethodKind, Status};
use archkeel_facts::SymbolFact;
use serde_json::json;

use super::eval_tests::{attr, class_rec, method_rec, ts_eval};
use crate::tree_tests::verdict;

#[test]
fn ts_constructor_and_opaque_class_conformity() {
    let mut ctor_provider = node("provider");
    ctor_provider["types"] = json!([{
        "kind": "opaque",
        "name": "Service",
        "binding": "shop.src.api_x2e_ts:Service",
        "methods": [{
            "name": "constructor",
            "binding": "shop.src.api_x2e_ts.Service:constructor",
            "signature": {"parameters": [{"name": "name", "type": "text"}], "returns": "unit"}
        }]
    }]);
    let ctor = ts_eval(ctor_provider, |s| {
        s.push(class_rec(
            "T1",
            "Service",
            ClassKind::Class,
            vec![],
            None,
            InventoryStatus::Complete,
        ));
        s.push(method_rec(
            "M1",
            "Service",
            "constructor",
            MethodKind::Constructor,
            false,
            &[("name", Some("string"))],
            None,
        ));
    });
    assert_eq!(verdict(&ctor, "SIG").0, "UNKNOWN");

    let mut opaque = node("provider");
    opaque["types"] =
        json!([{"kind": "opaque", "name": "Token", "binding": "shop.src.api_x2e_ts:Token"}]);
    let pass = ts_eval(opaque.clone(), |s| {
        s.push(class_rec(
            "T1",
            "Token",
            ClassKind::Class,
            vec![attr("A1", "secret", "private", Some("string"))],
            None,
            InventoryStatus::Complete,
        ));
    });
    let fail = ts_eval(opaque.clone(), |s| {
        s.push(class_rec(
            "T1",
            "Token",
            ClassKind::Class,
            vec![attr("A1", "raw", "public", Some("string"))],
            None,
            InventoryStatus::Complete,
        ));
    });
    let unknown = ts_eval(opaque, |s| {
        s.push(class_rec(
            "T1",
            "Token",
            ClassKind::Class,
            vec![],
            None,
            InventoryStatus::Partial,
        ));
    });
    assert_eq!(verdict(&pass, "SIG").0, "PASS");
    assert_eq!(verdict(&fail, "SIG").0, "FAIL");
    assert_eq!(verdict(&unknown, "SIG").0, "UNKNOWN");
}

#[test]
fn ts_static_method_cannot_disprove_an_inherited_instance_method() {
    let mut provider = node("provider");
    provider["types"] = json!([{
        "kind": "opaque", "name": "Counter", "binding": "shop.src.api_x2e_ts:Counter",
        "methods": [{"name": "count", "binding": "shop.src.api_x2e_ts.Base:count",
            "signature": {"parameters": [], "returns": "number"}}]
    }]);
    for (status, count, targets) in [
        (
            Status::Resolved,
            1,
            vec!["shop.src.api_x2e_ts.Base".to_owned()],
        ),
        (Status::Unresolved, 0, Vec::new()),
    ] {
        let outcomes = ts_eval(provider.clone(), |symbols| {
            for (id, name, kind) in [
                ("BASE", "Base", MethodKind::Instance),
                ("COUNTER", "Counter", MethodKind::Static),
            ] {
                let mut owner = class_rec(
                    id,
                    name,
                    ClassKind::Class,
                    vec![],
                    None,
                    InventoryStatus::Complete,
                );
                let mut method = method_rec(
                    &format!("{id}-COUNT"),
                    name,
                    "count",
                    kind,
                    false,
                    &[],
                    Some("number"),
                );
                let SymbolFact::Class(class) = &mut owner.data else {
                    panic!("expected a class");
                };
                let SymbolFact::Method(call) = &mut method.data else {
                    panic!("expected a method");
                };
                call.lexical_parent_id = Some(owner.id.clone());
                class.member_inventories[1]
                    .definition_ids
                    .push(method.id.clone());
                if kind == MethodKind::Static {
                    class.base_declarations.push(BaseDeclaration {
                        candidate_count: count,
                        candidates_truncated: Some(false),
                        evidence_ids: vec![EvidenceId::new("EVD-FILE-api")],
                        expression: "Parent".to_owned(),
                        id: FactId::new("COUNTER-BASE"),
                        reason: None,
                        relationship_kind: InheritanceKind::Inherits,
                        status,
                        targets: targets.clone(),
                    });
                }
                symbols.extend([owner, method]);
            }
        });
        let (word, reason) = verdict(&outcomes, "SIG");
        assert_eq!(word, "UNKNOWN", "{status:?}");
        assert!(reason
            .unwrap()
            .to_string()
            .contains("their bases are not proven"));
    }
}
