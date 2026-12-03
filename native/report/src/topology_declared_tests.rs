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
