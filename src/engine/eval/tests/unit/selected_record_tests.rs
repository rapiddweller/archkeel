// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::{attr, class_record, rust_eval};
use crate::hygiene::{contract_hygiene, Owners};
use crate::rule_kind_tests::rule;
use crate::tree_tests::verdict;
use crate::violation::Violation;
use archkeel_contract::testing::{node, tree};
use archkeel_facts::vocab::{ClassKind, InventoryStatus};
use archkeel_facts::SymbolFact;
use serde_json::json;

fn selected_order(open_fields: bool) -> serde_json::Value {
    let mut provider = node("provider");
    let mut ty = json!({
        "kind": "record",
        "name": "Order",
        "binding": "native.provider:Order",
        "fields": [{"name": "reference", "type": "text"}]
    });
    if open_fields {
        ty["open_fields"] = json!(true);
    }
    provider["types"] = json!([ty]);
    provider
}

#[test]
fn selected_record_allows_extra_public_field_while_closed_record_fails() {
    let attrs = || {
        vec![
            attr("FLD-ref", "reference", "public", Some("String")),
            attr("FLD-count", "count", "public", Some("i64")),
            attr("FLD-extra", "extra", "public", Some("bool")),
        ]
    };

    let open = rust_eval(selected_order(true), |syms| {
        syms.push(class_record(
            "DEF-Order",
            "Order",
            ClassKind::Class,
            attrs(),
            None,
            InventoryStatus::Complete,
        ));
    });
    assert_eq!(verdict(&open, "SIG").0, "PASS");

    let closed = rust_eval(selected_order(false), |syms| {
        syms.push(class_record(
            "DEF-Order",
            "Order",
            ClassKind::Class,
            attrs(),
            None,
            InventoryStatus::Complete,
        ));
    });
    assert_eq!(verdict(&closed, "SIG").0, "FAIL");
}

#[test]
fn selected_record_checks_promised_fields_and_preserves_evidence_on_fail() {
    let missing = rust_eval(selected_order(true), |syms| {
        syms.push(class_record(
            "DEF-Order",
            "Order",
            ClassKind::Class,
            vec![attr("FLD-extra", "extra", "public", Some("bool"))],
            None,
            InventoryStatus::Complete,
        ));
    });
    assert_eq!(verdict(&missing, "SIG").0, "FAIL");
    let sig = missing.iter().find(|o| o.rule() == "SIG").unwrap();
    assert!(matches!(
        sig.violations(),
        [Violation::SignatureMismatch(m)] if !m.evidence.is_empty() && m.place == "field reference" && m.observed == "missing"
    ));

    let wrong_type = rust_eval(selected_order(true), |syms| {
        syms.push(class_record(
            "DEF-Order",
            "Order",
            ClassKind::Class,
            vec![attr("FLD-ref", "reference", "public", Some("i64"))],
            None,
            InventoryStatus::Complete,
        ));
    });
    assert_eq!(verdict(&wrong_type, "SIG").0, "FAIL");

    let private_field = rust_eval(selected_order(true), |syms| {
        syms.push(class_record(
            "DEF-Order",
            "Order",
            ClassKind::Class,
            vec![attr("FLD-ref", "reference", "private", Some("String"))],
            None,
            InventoryStatus::Complete,
        ));
    });
    assert_eq!(verdict(&private_field, "SIG").0, "FAIL");
    let sig = private_field.iter().find(|o| o.rule() == "SIG").unwrap();
    assert!(matches!(
        sig.violations(),
        [Violation::SignatureMismatch(m)] if m.place == "field reference" && m.observed == "private"
    ));

    let enum_kind = rust_eval(selected_order(true), |syms| {
        syms.push(class_record(
            "DEF-Order",
            "Order",
            ClassKind::Enum,
            vec![attr("VAR-1", "Open", "public", None)],
            Some(vec!["Open".into()]),
            InventoryStatus::Complete,
        ));
    });
    assert_eq!(verdict(&enum_kind, "SIG").0, "FAIL");
    let sig = enum_kind.iter().find(|o| o.rule() == "SIG").unwrap();
    assert!(matches!(
        sig.violations(),
        [Violation::SignatureMismatch(m)] if m.place == "kind" && m.observed == "enumeration"
    ));
}

#[test]
fn selected_record_keeps_unknown_on_incomplete_evidence() {
    let partial = rust_eval(selected_order(true), |syms| {
        syms.push(class_record(
            "DEF-Order",
            "Order",
            ClassKind::Class,
            vec![attr("FLD-ref", "reference", "public", Some("String"))],
            None,
            InventoryStatus::Partial,
        ));
    });
    assert_eq!(verdict(&partial, "SIG").0, "UNKNOWN");

    let no_annotation = rust_eval(selected_order(true), |syms| {
        syms.push(class_record(
            "DEF-Order",
            "Order",
            ClassKind::Class,
            vec![attr("FLD-ref", "reference", "public", None)],
            None,
            InventoryStatus::Complete,
        ));
    });
    assert_eq!(verdict(&no_annotation, "SIG").0, "UNKNOWN");

    let unknown_promised_vis = rust_eval(selected_order(true), |syms| {
        syms.push(class_record(
            "DEF-Order",
            "Order",
            ClassKind::Class,
            vec![attr("FLD-ref", "reference", "unknown", Some("String"))],
            None,
            InventoryStatus::Complete,
        ));
    });
    assert_eq!(verdict(&unknown_promised_vis, "SIG").0, "UNKNOWN");

    let dynamic_owner = rust_eval(selected_order(true), |syms| {
        let mut rec = class_record(
            "DEF-Order",
            "Order",
            ClassKind::Class,
            vec![attr("FLD-ref", "reference", "public", Some("String"))],
            None,
            InventoryStatus::Complete,
        );
        if let SymbolFact::Class(data) = &mut rec.data {
            data.source_member_owner_static = Some(false);
        }
        syms.push(rec);
    });
    assert_eq!(verdict(&dynamic_owner, "SIG").0, "UNKNOWN");
}

#[test]
fn unknown_visibility_on_unselected_field_only_skips_for_open_fields() {
    let attrs = || {
        vec![
            attr("FLD-ref", "reference", "public", Some("String")),
            attr("FLD-extra", "extra", "unknown", Some("bool")),
        ]
    };

    let open = rust_eval(selected_order(true), |syms| {
        syms.push(class_record(
            "DEF-Order",
            "Order",
            ClassKind::Class,
            attrs(),
            None,
            InventoryStatus::Complete,
        ));
    });
    assert_eq!(verdict(&open, "SIG").0, "PASS");

    let closed = rust_eval(selected_order(false), |syms| {
        syms.push(class_record(
            "DEF-Order",
            "Order",
            ClassKind::Class,
            attrs(),
            None,
            InventoryStatus::Complete,
        ));
    });
    assert_eq!(verdict(&closed, "SIG").0, "UNKNOWN");
}

#[test]
fn hygiene_keeps_selected_record_fields_held_when_unmeasured_or_omittable() {
    let check_holds = |with_sig: bool, omittable: bool| {
        let mut root = node("sys");
        if with_sig {
            root["rules"] = json!([rule("SIG", "signature_conformity", json!({}))]);
        }
        let mut provider = node("provider");
        let mut field = json!({"name": "reference", "type": "text"});
        if omittable {
            field["omittable"] = json!(true);
        }
        provider["types"] = json!([{
            "kind": "record",
            "name": "Order",
            "binding": "native.provider:Order",
            "open_fields": true,
            "fields": [field]
        }]);
        let built = tree(&[("", root), ("crates/provider", provider)]).expect("tree");
        let rows = contract_hygiene(
            built.comparison(),
            &[],
            &[],
            None,
            Owners::Model,
            built.holds(),
        );
        rows.unread
            .iter()
            .any(|(cap, _)| *cap == "S8 member conformity")
    };

    assert!(check_holds(false, false));
    assert!(check_holds(true, true));
    assert!(!check_holds(true, false));
}
