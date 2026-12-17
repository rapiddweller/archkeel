// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

fn bound(pairs: &[(&str, &str)]) -> HashMap<String, Vec<String>> {
    let owned = |(name, origin): &(&str, &str)| (name.to_string(), vec![origin.to_string()]);
    pairs.iter().map(owned).collect()
}

#[test]
fn a_name_bound_to_a_module_that_holds_a_hazard_is_re_exported() {
    let all = [bound(&[
        ("cProfile", "cProfile"),
        ("mock", "unittest.mock"),
        ("os", "os"),
    ])];
    let table = table(all.iter());
    assert_eq!(
        find(&table, &["cProfile", "run"]).map(|x| x.1).as_deref(),
        Some("cProfile.run")
    );
    assert_eq!(
        find(&table, &["mock", "patch"]).map(|x| x.1).as_deref(),
        Some("unittest.mock.patch")
    );
    assert_eq!(find(&table, &["os", "path"]), None);
    assert_eq!(find(&table, &["cProfile", "Stats"]), None);
    assert_eq!(find(&table, &["run"]), None);
}

#[test]
fn many_modules_that_import_one_module_keep_one_origin() {
    let one = bound(&[("mock", "unittest.mock")]);
    let all = vec![one; 40];
    let table = table(all.iter());
    assert_eq!(table.get("mock").map(Vec::len), Some(1));
}

#[test]
fn a_from_import_of_a_re_exported_name_reads_the_chain_and_the_value() {
    let all = [bound(&[("cp", "cProfile")])];
    let table = table(all.iter());
    let found = find_from(
        &table,
        Some(&vec!["app.util.cp".to_owned()]),
        "app.util.cp",
        &["run"],
    )
    .map(|x| x.1);
    assert_eq!(found.as_deref(), Some("cProfile.run"));
    assert!(value(&table, "app.util.cp"));
    assert!(!value(&table, "app.util.other"));
    assert!(!value(&table, "cp"));
    assert!(value(&table, "unittest"));
}
