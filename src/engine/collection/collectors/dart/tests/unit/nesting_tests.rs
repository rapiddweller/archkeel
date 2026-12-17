// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn the_count_passes_the_bound_at_one_byte() {
    let text = "(".repeat(MAX_OPENERS + 1);
    assert_eq!(openers_overflow(text.as_bytes()), Some(MAX_OPENERS));
    assert_eq!(openers_overflow(text.as_bytes().get(1..).unwrap()), None);
}

#[test]
fn a_closing_bracket_in_a_comment_or_a_string_never_lowers_the_count() {
    for filler in ["/*)*/", "// )))\n", "')]}'", "]", "}"] {
        let text = format!("({filler}").repeat(MAX_OPENERS + 1);
        assert!(openers_overflow(text.as_bytes()).is_some(), "{filler}");
    }
}
