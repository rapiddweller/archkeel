// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: the source navigation of AD-4407, which binds a call record to a function or method
// record of the same reply (AD-2883).

use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::{MethodKind, Status};
use archkeel_facts::{CallFact, Section, SymbolFact};

use archkeel_facts::envelope::SectionName;

use crate::tests::{reply_of, reply_with};

const SHOP: &str =
    "class Cart {\n  void add(int n) { _log(n); }\n  static Cart empty() => Cart();\n}\n\
    void _log(int n) { print(n); }\nfinal start = Cart.empty();\n";

#[test]
fn functions_and_methods_are_symbols_of_their_module_and_class() {
    let reply = reply_of(&[("pubspec.yaml", "name: shop\n"), ("lib/cart.dart", SHOP)]);
    let mut found: Vec<(String, Option<MethodKind>, Option<String>)> = Vec::new();
    for section in &reply.facts.sections {
        let Section::Symbols(rows) = section else {
            continue;
        };
        for row in rows {
            if let SymbolFact::Function(data) | SymbolFact::Method(data) = row.payload() {
                found.push((
                    data.qualified_name.clone(),
                    data.method_kind,
                    data.parent.clone(),
                ));
            }
        }
    }
    found.sort();
    assert_eq!(
        found,
        [
            (
                "shop.cart.Cart.add".to_owned(),
                Some(MethodKind::Instance),
                Some("shop.cart.Cart".to_owned())
            ),
            (
                "shop.cart.Cart.empty".to_owned(),
                Some(MethodKind::Static),
                Some("shop.cart.Cart".to_owned())
            ),
            ("shop.cart._log".to_owned(), None, None),
        ]
    );
}

#[test]
fn each_written_call_is_unresolved_and_names_its_scope() {
    let reply = reply_of(&[("pubspec.yaml", "name: shop\n"), ("lib/cart.dart", SHOP)]);
    let mut definitions = std::collections::HashMap::new();
    let mut calls = Vec::new();
    for section in &reply.facts.sections {
        match section {
            Section::Symbols(rows) => {
                definitions.extend(rows.iter().filter_map(|row| match row.payload() {
                    SymbolFact::Function(data) | SymbolFact::Method(data) => {
                        Some((row.fact_id().clone(), data.qualified_name.clone()))
                    }
                    _ => None,
                }))
            }
            Section::Calls(rows) => calls.extend(rows.iter().map(|row| row.payload().clone())),
            _ => {}
        }
    }
    let mut found: Vec<(String, String, Option<String>)> = calls
        .iter()
        .filter_map(|call| match call {
            CallFact::Calls(data) => Some(data),
            _ => None,
        })
        .map(|data| {
            assert_eq!(data.status, Status::Unresolved);
            assert!(data.targets.is_empty());
            let definition = match &data.source_definition_id {
                Nullable::Value(id) => definitions.get(id).cloned(),
                _ => None,
            };
            (
                data.expression.clone(),
                data.source_scope.clone(),
                definition,
            )
        })
        .collect();
    found.sort();
    let scope = |name: &str| (name.to_owned(), Some(name.to_owned()));
    assert_eq!(
        found,
        [
            (
                "Cart".to_owned(),
                scope("shop.cart.Cart.empty").0,
                scope("shop.cart.Cart.empty").1
            ),
            ("Cart.empty".to_owned(), "shop.cart".to_owned(), None),
            (
                "_log".to_owned(),
                scope("shop.cart.Cart.add").0,
                scope("shop.cart.Cart.add").1
            ),
            (
                "print".to_owned(),
                scope("shop.cart._log").0,
                scope("shop.cart._log").1
            ),
        ]
    );
}

#[test]
fn a_module_is_not_a_caller_from_another_library() {
    let reply = reply_of(&[
        ("pubspec.yaml", "name: shop\n"),
        (
            "lib/a.dart",
            "void b() {} class b2 { void f() { print(1); } }",
        ),
        ("lib/a/b.dart", "final x = DateTime.now();"),
        ("lib/a/b2.dart", "void f() { print(2); }"),
    ]);
    let callers: std::collections::HashMap<_, _> = reply
        .facts
        .sections
        .iter()
        .filter_map(|section| match section {
            Section::Symbols(rows) => Some(rows),
            _ => None,
        })
        .flatten()
        .filter_map(|row| match row.payload() {
            SymbolFact::Function(data) | SymbolFact::Method(data) => {
                Some((row.fact_id(), &data.source_file))
            }
            _ => None,
        })
        .collect();
    let mut checked = Vec::new();
    for section in &reply.facts.sections {
        let Section::Calls(rows) = section else {
            continue;
        };
        for row in rows {
            let CallFact::Calls(data) = row.payload() else {
                continue;
            };
            if data.expression == "DateTime.now" {
                assert_eq!(data.source_scope, "shop.a.b");
                assert_eq!(data.source_definition_id, Nullable::Absent);
            } else {
                assert_eq!(data.source_scope, "shop.a.b2.f");
                let caller_file = match &data.source_definition_id {
                    Nullable::Value(id) => callers.get(id).copied(),
                    Nullable::Absent | Nullable::Null => None,
                };
                assert_eq!(caller_file, Some(&data.source_file));
            }
            checked.push(data.expression.as_str());
        }
    }
    checked.sort();
    assert_eq!(checked, ["DateTime.now", "print", "print"]);
}

#[test]
fn a_reply_without_call_sites_keeps_the_sections_of_verification() {
    // AD-2883: no rule reads a Dart call, so a verification scan does not pay for the calls.
    let reply = reply_with(
        &[("pubspec.yaml", "name: shop\n"), ("lib/cart.dart", SHOP)],
        false,
    );
    assert_eq!(
        reply.facts.capabilities.sections,
        [
            SectionName::Symbols,
            SectionName::Imports,
            SectionName::Unknowns
        ]
    );
    assert!(!reply
        .facts
        .sections
        .iter()
        .any(|section| matches!(section, Section::Calls(_))));
}
