// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The shared text rules of Python `str` (AD-327, AD-1870).

#![deny(unreachable_pub)]

/// `str.splitlines()`: the lines without their line breaks.
pub fn splitlines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    visit_lines(text, |line| lines.push(line));
    lines
}

/// Count `str.splitlines()` without storing the lines.
pub fn line_count(text: &str) -> u64 {
    let mut lines = 0;
    visit_lines(text, |_| lines += 1);
    lines
}

fn visit_lines<'a>(text: &'a str, mut visit: impl FnMut(&'a str)) {
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let breaks = matches!(
            c,
            '\n' | '\r'
                | '\u{b}'
                | '\u{c}'
                | '\u{1c}'
                | '\u{1d}'
                | '\u{1e}'
                | '\u{85}'
                | '\u{2028}'
                | '\u{2029}'
        );
        if !breaks {
            continue;
        }
        visit(text.get(start..at).unwrap_or(""));
        let crlf = c == '\r' && chars.peek().is_some_and(|(_, next)| *next == '\n');
        if crlf {
            chars.next();
        }
        start = at
            .saturating_add(c.len_utf8())
            .saturating_add(usize::from(crlf));
    }
    if start < text.len() {
        visit(text.get(start..).unwrap_or(""));
    }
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
    }
}
