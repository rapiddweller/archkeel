// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

#[test]
fn sequence_work_is_exact() {
    let tree = crate::test_tree("match value:\n case [a, b, *rest]: pass", 14).unwrap();
    let ruff_python_ast::Stmt::Match(node) = &tree.body[0] else {
        return;
    };
    let mut work = super::Work::new();
    assert_eq!(super::check(&node.cases, &mut work), None);
    assert_eq!(work.used(), 9);
}
