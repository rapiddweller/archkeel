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
#[path = "../tests/unit/lib_tests.rs"]
mod tests;
