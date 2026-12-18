// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn a_blank_file_holds_only_ascii_white_space() {
    assert!(is_blank(b" \t\n\r\x0b\x0c"));
    assert!(is_blank(b""));
    // `bytes.strip` keeps U+00A0 (two bytes in UTF-8) and the byte 0x1c.
    assert!(!is_blank("\u{a0}".as_bytes()));
    assert!(!is_blank(b"\x1c"));
}

#[test]
fn a_code_point_that_unicode_14_does_not_assign_is_unassigned() {
    assert!(is_assigned('a') && is_assigned('\u{e000}') && is_assigned('\u{1fae0}'));
    for c in [
        '\u{10d40}',
        '\u{1fae8}',
        '\u{378}',
        '\u{fffe}',
        '\u{10ffff}',
    ] {
        assert!(!is_assigned(c), "U+{:04X}", u32::from(c));
    }
}

#[test]
fn word_and_space_bytes_match_ascii_rules() {
    assert!(is_word_byte(b'a') && is_word_byte(b'Z') && is_word_byte(b'_') && is_word_byte(b'0'));
    assert!(!is_word_byte(b'-') && !is_word_byte(b' '));
    assert!(is_space_byte(b' ') && is_space_byte(b'\t') && is_space_byte(b'\n'));
    assert!(!is_space_byte(b'a') && !is_space_byte(0x1c));
}
