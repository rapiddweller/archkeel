// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

#[test]
fn comprehension_conditions_have_an_exact_work_charge() {
    let tree = crate::test_tree("[x for x in values if a if b]", 14).unwrap();
    let mut work = super::Work::new();
    let bindings = super::bindings(&tree.body, &mut work);
    assert!(bindings.names.is_empty());
    assert_eq!(work.used(), 8);
}
