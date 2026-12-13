// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Shared lexical helpers and result types for comparing written type annotations against `DeclaredType`.

/// The result of one comparison.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Compared {
    /// The annotation is the mapped form of the declared type.
    Same,
    /// The annotation is a proven other type.
    Differ,
    /// The form is outside the mapping table: the cause is `annotation form not mapped`.
    Unmapped,
}

/// Delimiter tracking modes for top-level type annotation splitting.
#[derive(Clone, Copy)]
pub(crate) enum Delims {
    Brackets,
    Rust,
    TypeScript,
}

/// Split at a top-level separator for Python (`Brackets`), Rust, or TypeScript. `None` if unbalanced.
pub(crate) fn split_balanced(text: &str, sep: char, mode: Delims) -> Option<Vec<&str>> {
    let (mut p, mut b, mut c, mut a, mut start, mut prev) = (0_i32, 0_i32, 0_i32, 0_i32, 0, ' ');
    let (parens, braces, arrow) = match mode {
        Delims::Brackets => (false, false, ' '),
        Delims::Rust => (true, false, '-'),
        Delims::TypeScript => (true, true, '='),
    };
    let mut parts = Vec::new();
    for (idx, ch) in text.char_indices() {
        let track_angle = parens && (braces || (p == 0 && b == 0));
        match ch {
            '[' => b += 1,
            ']' => b -= 1,
            '(' if parens => p += 1,
            ')' if parens => p -= 1,
            '{' if braces => c += 1,
            '}' if braces => c -= 1,
            '<' if track_angle => a += 1,
            '>' if track_angle && prev != arrow => a -= 1,
            _ if ch == sep && p == 0 && b == 0 && c == 0 && a == 0 => {
                parts.push(&text[start..idx]);
                start = idx + ch.len_utf8();
            }
            _ => {}
        }
        if p < 0 || b < 0 || c < 0 || a < 0 {
            return None;
        }
        prev = ch;
    }
    (p == 0 && b == 0 && c == 0 && a == 0).then(|| {
        parts.push(&text[start..]);
        parts
    })
}

/// Combine multiple comparison outcomes, prioritizing `Differ` over `Unmapped` over `Same`.
pub(crate) fn all(results: impl IntoIterator<Item = Compared>) -> Compared {
    let mut found = Compared::Same;
    for result in results {
        match result {
            Compared::Differ => return Compared::Differ,
            Compared::Unmapped => found = Compared::Unmapped,
            Compared::Same => {}
        }
    }
    found
}

/// Map a declared builtin type name to its Python spelling.
pub(crate) fn builtin(name: &str) -> Option<&'static str> {
    Some(match name {
        "bool" => "bool",
        "integer" => "int",
        "number" => "float",
        "text" => "str",
        "bytes" => "bytes",
        "unit" => "None",
        _ => return None,
    })
}

/// True when `text` is enclosed by a single matching pair of `open` and `close` delimiters.
pub(crate) fn wrapped_by(text: &str, open: char, close: char) -> bool {
    let mut depth = 0_i32;
    text.starts_with(open)
        && text.ends_with(close)
        && text.char_indices().any(|(i, ch)| {
            depth += i32::from(ch == open) - i32::from(ch == close);
            depth == 0 && i + ch.len_utf8() == text.len()
        })
}
