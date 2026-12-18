// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Character classes and whitespace rules for Dart, pinned to the Python 3.11 oracle.

use std::sync::OnceLock;

use crate::unicode_tables::ASSIGNED;

static ASSIGNED_RANGES: OnceLock<Vec<(u32, u32)>> = OnceLock::new();

/// The ranges of a generated table text: `START-END` in hex, separated by white space.
pub(crate) fn ranges(text: &str) -> Vec<(u32, u32)> {
    text.split_whitespace()
        .filter_map(|cell| {
            let (start, end) = cell.split_once('-')?;
            let start = u32::from_str_radix(start, 16).ok()?;
            Some((start, u32::from_str_radix(end, 16).ok()?))
        })
        .collect()
}

/// The code point is assigned in Unicode 14, the Unicode version of the oracle Python 3.11.
pub(crate) fn is_assigned(c: char) -> bool {
    in_table(ASSIGNED_RANGES.get_or_init(|| ranges(ASSIGNED)), c)
}

/// The code point is in one of the sorted inclusive ranges of `table`.
fn in_table(table: &[(u32, u32)], c: char) -> bool {
    let code = u32::from(c);
    let after = table.partition_point(|(start, _)| *start <= code);
    after
        .checked_sub(1)
        .and_then(|at| table.get(at))
        .is_some_and(|(_, end)| code <= *end)
}

/// `\w` of a `bytes` pattern: an ASCII letter, an ASCII digit or `_`.
pub(crate) fn is_word_byte(value: u8) -> bool {
    value.is_ascii_alphanumeric() || value == b'_'
}

/// `\s` of a `bytes` pattern and the white space of `bytes.strip`.
pub(crate) fn is_space_byte(value: u8) -> bool {
    matches!(value, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}

/// `text[:count]` for code points.
pub(crate) fn first_chars(text: &str, count: usize) -> &str {
    match text.char_indices().nth(count) {
        Some((end, _)) => text.get(..end).unwrap_or(text),
        None => text,
    }
}

/// `bytes.strip()` is empty: the bytes hold only ASCII white space.
pub(crate) fn is_blank(raw: &[u8]) -> bool {
    raw.iter().all(|byte| is_space_byte(*byte))
}

#[cfg(test)]
#[path = "../tests/unit/characters_tests.rs"]
mod tests;
