// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The shared text rules of Python `str` (AD-327, AD-1870).

#![deny(unreachable_pub)]

/// `str.splitlines()`: the lines without their line breaks.
pub fn splitlines(text: &str) -> Vec<&str> {
    lines(text).collect()
}

/// Count `str.splitlines()` without storing the lines.
pub fn line_count(text: &str) -> u64 {
    lines(text).count() as u64
}

fn lines(mut text: &str) -> impl Iterator<Item = &str> {
    std::iter::from_fn(move || {
        if text.is_empty() {
            return None;
        }
        let Some((at, c)) = text.char_indices().find(|(_, c)| {
            matches!(
                c,
                '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{1c}'
                    ..='\u{1e}' | '\u{85}' | '\u{2028}' | '\u{2029}'
            )
        }) else {
            return Some(std::mem::take(&mut text));
        };
        let (line, rest) = text.split_at(at);
        text = &rest[c.len_utf8()..];
        if c == '\r' && text.starts_with('\n') {
            text = &text[1..];
        }
        Some(line)
    })
}

/// `str.rstrip()`: Unicode white space plus the four Python separators.
pub fn rstrip(text: &str) -> &str {
    text.trim_end_matches(|c: char| c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c))
}

#[cfg(test)]
mod tests {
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
}
