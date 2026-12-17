// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::{hash, normalize, Hashes};
use ruff_text_size::{Ranged, TextRange, TextSize};

#[test]
fn whitespace_and_comments_do_not_change_it_and_code_does() {
    let site = hash("eval('1+1')");
    assert_eq!(site, hash("eval(  '1+1'  # a formula\n)"));
    assert_ne!(site, hash("eval(input())"));
    assert_ne!(site, hash("eval('1+2')"));
    assert_eq!(site.len(), 16);
    assert_eq!(
        normalize("eval('1+1')"),
        normalize("eval(  '1+1'  # formula\n)")
    );
}

#[test]
fn statement_hash_requires_a_statement_that_contains_the_site() {
    let module = crate::test_module("eval('x')\n", 13);
    let statement = module.tree.body[0].range();
    let site = TextRange::new(TextSize::from(0), TextSize::from(4));
    let outside = TextRange::new(statement.end(), statement.end() + TextSize::from(1));
    let mut hashes = Hashes::default();
    assert_eq!(hashes.of(0, &module, None, site), None);
    assert_eq!(hashes.of(0, &module, Some(statement), outside), None);
    assert_eq!(
        hashes.of(0, &module, Some(statement), site),
        Some(hash("eval('x')"))
    );
}
