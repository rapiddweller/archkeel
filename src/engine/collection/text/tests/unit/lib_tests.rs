// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::{line_count, splitlines};

// The expected values come from Python 3.11 `str.splitlines`.
#[test]
fn splitlines_breaks_where_python_breaks() {
    assert_eq!(splitlines("a\nb\r\nc\rd"), ["a", "b", "c", "d"]);
    assert_eq!(splitlines("a\n\nb\n"), ["a", "", "b"]);
    assert_eq!(
        splitlines("a\u{0b}b\u{0c}c\u{1c}d\u{1d}e\u{1e}f\u{85}g\u{2028}h\u{2029}i"),
        ["a", "b", "c", "d", "e", "f", "g", "h", "i"]
    );
    assert_eq!(splitlines(""), Vec::<&str>::new());
    assert_eq!(splitlines("\r\n"), [""]);
    assert_eq!(splitlines("\r\r\n"), ["", ""]);
    // U+001F and U+00A0 are white space, but not line breaks.
    assert_eq!(splitlines("a\u{1f}b\u{a0}c"), ["a\u{1f}b\u{a0}c"]);
    assert_eq!(line_count("a\r\n\r\nb\u{2028}"), 3);
    assert_eq!(line_count(""), 0);
    let mixed = "α\r\n\nβ\u{2029}尾";
    assert_eq!(splitlines(mixed), ["α", "", "β", "尾"]);
    assert_eq!(line_count(mixed), 4);
}
