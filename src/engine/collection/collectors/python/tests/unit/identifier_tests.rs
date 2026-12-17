// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn the_identifier_walk_charges_nodes_names_and_dotted_segments() {
    let tree = crate::test_tree("import alpha.beta as gamma", 14).unwrap();
    let mut check = Constants {
        work: super::super::work::Work::new(),
        depth: 0,
        reason: None,
    };
    check.visit_body(&tree.body);
    assert_eq!(check.reason, None);
    assert_eq!(check.work.used(), 20);
}
