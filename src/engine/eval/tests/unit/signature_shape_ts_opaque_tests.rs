// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_contract::testing::node;
use archkeel_facts::vocab::{ClassKind, InventoryStatus, MethodKind};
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
