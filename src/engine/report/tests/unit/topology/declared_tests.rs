// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use std::collections::BTreeMap;

use super::{requires, Declared, Require};

fn pair(source: &str, target: &str) -> ((String, String), Declared) {
    ((source.to_owned(), target.to_owned()), Declared::default())
}

fn row(source: &str, target: &str, imports: usize) -> Require {
    Require {
        source: source.to_owned(),
        target: target.to_owned(),
        contract_digest: String::new(),
        imports,
        rationale: String::new(),
        through: Vec::new(),
        granted_operations: Vec::new(),
        type_bindings: Vec::new(),
        effective_uses: Vec::new(),
    }
}

#[test]
fn a_declared_pair_counts_the_observed_imports_and_an_unused_pair_counts_zero() {
    let pairs = BTreeMap::from([pair("api", "core"), pair("api", "store")]);
    let counts = BTreeMap::from([(("api", "core"), 3), (("core", "api"), 7)]);
    let rows = requires(pairs, &counts);
    assert_eq!(rows, [row("api", "core", 3), row("api", "store", 0)]);
}

#[test]
fn declared_rows_use_the_model_counts_without_rolling_them_up_again() {
    let pairs = BTreeMap::from([pair("api", "core"), pair("api.http", "api.cli")]);
    let counts = BTreeMap::from([(("api", "core"), 3), (("api.http", "api.cli"), 4)]);
    let rows = requires(pairs, &counts);
    assert_eq!(rows, [row("api", "core", 3), row("api.http", "api.cli", 4)]);
}

#[test]
fn declared_require_serializes_granted_operations_and_type_bindings_only_when_present() {
    let empty = serde_json::to_value(row("api", "core", 0)).unwrap();
    assert!(empty.get("granted_operations").is_none());
    assert!(empty.get("type_bindings").is_none());

    let pairs = BTreeMap::from([(
        ("api".to_owned(), "core".to_owned()),
        Declared {
            rationale: "Call op1.".to_owned(),
            through: vec!["app.core:op1".to_owned()],
            granted_operations: vec!["public.op1".to_owned()],
            type_bindings: vec!["app.core:ResultType".to_owned()],
            uses: Vec::new(),
            contract_digest: "abc".to_owned(),
        },
    )]);
    let rows = requires(pairs, &BTreeMap::new());
    let json = serde_json::to_value(&rows[0]).unwrap();
    assert_eq!(json["through"], serde_json::json!(["app.core:op1"]));
    assert_eq!(
        json["granted_operations"],
        serde_json::json!(["public.op1"])
    );
    assert_eq!(
        json["type_bindings"],
        serde_json::json!(["app.core:ResultType"])
    );
}
