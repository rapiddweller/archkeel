// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn a_text_that_does_not_parse_has_no_expression() {
    let text = |source: &str| match crate::parse::expression(source) {
        Ok(Expr::Call(_)) => "call",
        Ok(_) => "other",
        Err(_) => "none",
    };
    assert_eq!(text("__import__('a.b')"), "call");
    assert_eq!(text("  List[int]  "), "other");
    assert_eq!(text("not valid code ("), "none");
    assert_eq!(text("x = 1"), "none");
}
