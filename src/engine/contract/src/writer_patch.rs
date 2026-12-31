// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Minimal RFC 8259 byte-span array append for the Contract Writer.
//!
//! Editing one operation should not rewrite unrelated compact lines or line endings in the same
//! contract file. When a target array already exists and its formatting can be preserved safely,
//! this module splices only the new entry (and its separator) into the original bytes.

use std::fmt::Write as _;

use serde::de::{DeserializeOwned, IgnoredAny};
use serde_json::Value;

/// One navigation step from the JSON document root to the target array.
pub(super) enum Step {
    Key(&'static str),
    ArrayMatch { key: &'static str, value: String },
}

/// Insert `item` at the end of the JSON array at `path` while preserving every unrelated byte.
///
/// Returns `None` when the target path does not resolve to an array or the surrounding formatting
/// cannot be preserved safely, so the caller can fall back to full pretty serialization.
pub(super) fn insert_into_array(raw: &[u8], path: &[Step], item: &Value) -> Option<Vec<u8>> {
    let (open, close, last_span) = locate_array(raw, path)?;
    let array_slice = &raw[open..close];
    let inner = &raw[open + 1..close - 1];
    let nl = detect_newline(raw, array_slice);

    let Some((last_start, last_end)) = last_span else {
        let spaced = sep_spacing(raw).unwrap_or(false);
        let compact = format_value(item, "", "", nl, spaced, false)?;
        let replacement = if inner.contains(&b'\n') {
            let close_indent = leading_indent(raw, close - 1)?;
            let unit = infer_indent_unit(raw, "").unwrap_or("  ");
            format!("{nl}{close_indent}{unit}{compact}{nl}{close_indent}")
        } else {
            compact
        };
        return Some(splice(raw, open + 1, close - 1, replacement.as_bytes()));
    };

    let last_bytes = &raw[last_start..last_end];
    let spaced = sep_spacing(last_bytes)
        .or_else(|| sep_spacing(raw))
        .unwrap_or(false);
    let multiline = last_bytes.contains(&b'\n');

    if inner.contains(&b'\n') {
        if let Some(elem_indent) = leading_indent(raw, last_start) {
            let unit = if multiline {
                infer_indent_unit(last_bytes, elem_indent).unwrap_or("  ")
            } else {
                ""
            };
            let formatted = format_value(item, elem_indent, unit, nl, spaced, multiline)?;
            let insert = format!(",{nl}{elem_indent}{formatted}");
            return Some(splice(raw, last_end, last_end, insert.as_bytes()));
        }
        // Refuse to splice a multi-line element after non-whitespace on the same line.
        if multiline {
            return None;
        }
    }

    let compact = format_value(item, "", "", nl, spaced, false)?;
    let insert = format!(", {compact}");
    Some(splice(raw, last_end, last_end, insert.as_bytes()))
}

fn splice(raw: &[u8], start: usize, end: usize, replacement: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len() - (end - start) + replacement.len());
    out.extend_from_slice(&raw[..start]);
    out.extend_from_slice(replacement);
    out.extend_from_slice(&raw[end..]);
    out
}

fn detect_newline(raw: &[u8], array_slice: &[u8]) -> &'static str {
    if array_slice.windows(2).any(|w| w == b"\r\n") {
        "\r\n"
    } else if array_slice.contains(&b'\n') {
        "\n"
    } else if raw.windows(2).any(|w| w == b"\r\n") {
        "\r\n"
    } else {
        "\n"
    }
}

/// Return horizontal whitespace between the start of `pos`'s line and `pos`, or `None` if code precedes it.
fn leading_indent(raw: &[u8], pos: usize) -> Option<&str> {
    let start = raw[..pos]
        .iter()
        .rposition(|&b| b == b'\n')
        .map_or(0, |idx| idx + 1);
    let prefix = &raw[start..pos];
    prefix
        .iter()
        .all(|&b| matches!(b, b' ' | b'\t'))
        .then(|| std::str::from_utf8(prefix).ok())
        .flatten()
}

fn infer_indent_unit<'a>(bytes: &'a [u8], base: &str) -> Option<&'a str> {
    for (idx, &b) in bytes.iter().enumerate() {
        if b != b'\n' {
            continue;
        }
        let rest = &bytes[idx + 1..];
        let len = rest
            .iter()
            .take_while(|&&c| matches!(c, b' ' | b'\t'))
            .count();
        if rest.get(len).is_some_and(|&c| !matches!(c, b'\r' | b'\n')) {
            let unit = std::str::from_utf8(&rest[..len]).ok()?.strip_prefix(base)?;
            if !unit.is_empty() {
                return Some(unit);
            }
        }
    }
    None
}

/// Detect whether the first `:` or `,` outside JSON strings is followed by horizontal whitespace.
fn sep_spacing(bytes: &[u8]) -> Option<bool> {
    let mut scanner = Scanner::new(bytes);
    while let Some(&b) = scanner.bytes.get(scanner.pos) {
        match b {
            b'"' => scanner.skip_value()?,
            b':' | b',' => {
                return Some(matches!(
                    scanner.bytes.get(scanner.pos + 1),
                    Some(b' ' | b'\t')
                ));
            }
            _ => scanner.pos += 1,
        }
    }
    None
}

struct Style<'a> {
    unit: &'a str,
    nl: &'a str,
    spaced: bool,
    multiline: bool,
}

fn format_value(
    value: &Value,
    indent: &str,
    unit: &str,
    nl: &str,
    spaced: bool,
    multiline: bool,
) -> Option<String> {
    let style = Style {
        unit,
        nl,
        spaced,
        multiline,
    };
    let mut out = String::new();
    write_value(&mut out, value, indent, &style)?;
    Some(out)
}

fn write_sep(out: &mut String, first: bool, indent: &str, style: &Style<'_>) {
    if !first {
        out.push(',');
        if !style.multiline && style.spaced {
            out.push(' ');
        }
    }
    if style.multiline {
        out.push_str(style.nl);
        out.push_str(indent);
    }
}

fn next_indent(indent: &str, style: &Style<'_>) -> String {
    if style.multiline {
        format!("{indent}{}", style.unit)
    } else {
        String::new()
    }
}

fn write_value(out: &mut String, value: &Value, indent: &str, style: &Style<'_>) -> Option<()> {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(flag) => out.push_str(if *flag { "true" } else { "false" }),
        Value::Number(number) => write!(out, "{number}").ok()?,
        Value::String(text) => out.push_str(&serde_json::to_string(text).ok()?),
        Value::Array(items) if items.is_empty() => out.push_str("[]"),
        Value::Object(entries) if entries.is_empty() => out.push_str("{}"),
        Value::Array(items) => {
            let next = next_indent(indent, style);
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                write_sep(out, index == 0, &next, style);
                write_value(out, item, &next, style)?;
            }
            if style.multiline {
                out.push_str(style.nl);
                out.push_str(indent);
            }
            out.push(']');
        }
        Value::Object(entries) => {
            let next = next_indent(indent, style);
            out.push('{');
            for (index, (key, item)) in entries.iter().enumerate() {
                write_sep(out, index == 0, &next, style);
                out.push_str(&serde_json::to_string(key).ok()?);
                out.push_str(if style.multiline || style.spaced {
                    ": "
                } else {
                    ":"
                });
                write_value(out, item, &next, style)?;
            }
            if style.multiline {
                out.push_str(style.nl);
                out.push_str(indent);
            }
            out.push('}');
        }
    }
    Some(())
}

type ArraySpan = (usize, usize, Option<(usize, usize)>);

fn locate_array(raw: &[u8], path: &[Step]) -> Option<ArraySpan> {
    let mut scanner = Scanner::new(raw);
    scanner.skip_ws();
    for step in path {
        match step {
            Step::Key(target) => scanner.enter_object_key(target)?,
            Step::ArrayMatch { key, value } => scanner.enter_array_match(key, value)?,
        }
        scanner.skip_ws();
    }
    scanner.inspect_array()
}

struct Scanner<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Scanner<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\r' | b'\n')) {
            self.pos += 1;
        }
    }

    fn expect(&mut self, expected: u8) -> Option<()> {
        (self.peek() == Some(expected)).then(|| self.pos += 1)
    }

    /// Advance past `,` (`Some(true)`) or `close` (`Some(false)`).
    fn next_item(&mut self, close: u8) -> Option<bool> {
        self.skip_ws();
        match self.peek()? {
            b',' => {
                self.pos += 1;
                self.skip_ws();
                Some(true)
            }
            b if b == close => {
                self.pos += 1;
                Some(false)
            }
            _ => None,
        }
    }

    fn parse_value<T: DeserializeOwned>(&mut self) -> Option<T> {
        let mut stream =
            serde_json::Deserializer::from_slice(&self.bytes[self.pos..]).into_iter::<T>();
        let value = stream.next()?.ok()?;
        self.pos += stream.byte_offset();
        Some(value)
    }

    fn skip_value(&mut self) -> Option<()> {
        self.parse_value::<IgnoredAny>().map(|_| ())
    }

    fn enter_object_key(&mut self, target: &str) -> Option<()> {
        self.expect(b'{')?;
        self.skip_ws();
        if self.peek() == Some(b'}') {
            return None;
        }
        loop {
            if self.peek() != Some(b'"') {
                return None;
            }
            let key: String = self.parse_value()?;
            self.skip_ws();
            self.expect(b':')?;
            self.skip_ws();
            if key == target {
                return Some(());
            }
            self.skip_value()?;
            if !self.next_item(b'}')? {
                return None;
            }
        }
    }

    fn enter_array_match(&mut self, key: &str, value: &str) -> Option<()> {
        self.expect(b'[')?;
        self.skip_ws();
        if self.peek() == Some(b']') {
            return None;
        }
        loop {
            let elem_start = self.pos;
            let elem: Value = self.parse_value()?;
            if elem.get(key).and_then(Value::as_str) == Some(value) {
                self.pos = elem_start;
                return Some(());
            }
            if !self.next_item(b']')? {
                return None;
            }
        }
    }

    fn inspect_array(&mut self) -> Option<ArraySpan> {
        let open = self.pos;
        self.expect(b'[')?;
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Some((open, self.pos, None));
        }
        let mut last_span;
        loop {
            let elem_start = self.pos;
            self.skip_value()?;
            last_span = Some((elem_start, self.pos));
            if !self.next_item(b']')? {
                return Some((open, self.pos, last_span));
            }
        }
    }
}
