// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! A place in a source file: the evidence that a fact cites.

use archkeel_facts::envelope::Evidence;
use proc_macro2::{LineColumn, Span};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Site {
    pub line: i64,
    pub end_line: i64,
    pub column: i64,
    pub excerpt: String,
}

pub(super) const MAX_SIGNATURE_BYTES: usize = 4096;
pub(super) const MAX_CALL_LINE_BYTES: usize = 4096;

impl Site {
    pub(super) fn call_locations(
        lines: &[&str],
        span: Span,
        callee: Option<Span>,
    ) -> (Site, Option<Site>) {
        let mut anchor = Site::preview(lines, span);
        let callee = callee
            .filter(|span| span.byte_range().len() <= MAX_CALL_LINE_BYTES)
            .and_then(Site::exact);
        let line = span.start().line.saturating_sub(1);
        if let (Some(callee), Some(raw)) = (
            callee,
            lines
                .get(line)
                .filter(|line| line.len() <= MAX_CALL_LINE_BYTES),
        ) {
            anchor.excerpt = (*raw).to_owned();
            return (anchor, Some(callee));
        }
        (anchor, None)
    }

    pub(crate) fn cite(&self, file: &str, records: &mut BTreeMap<String, Evidence>) -> String {
        let evidence = Evidence::at(file, self.line, self.end_line, self.column, &self.excerpt);
        let id = evidence.id.as_str().to_owned();
        records.insert(id.clone(), evidence);
        id
    }

    pub(super) fn preview(lines: &[&str], span: Span) -> Self {
        let (start, end) = (span.start(), span.end());
        let line = lines.get(start.line.saturating_sub(1)).copied();
        Self {
            line: i64::try_from(start.line).unwrap_or(i64::MAX),
            end_line: i64::try_from(end.line).unwrap_or(i64::MAX),
            column: i64::try_from(start.column).unwrap_or(i64::MAX),
            excerpt: line.unwrap_or("").trim().chars().take(200).collect(),
        }
    }

    pub(super) fn exact(span: Span) -> Option<Self> {
        Self::at(span.start(), span.end(), span.source_text()?)
    }

    pub(super) fn at(start: LineColumn, end: LineColumn, excerpt: String) -> Option<Self> {
        let (line, column) = coordinates(start)?;
        let (end_line, _) = coordinates(end)?;
        Some(Self {
            line,
            end_line,
            column,
            excerpt,
        })
    }
}

pub(super) fn coordinates(at: LineColumn) -> Option<(i64, i64)> {
    Some((i64::try_from(at.line).ok()?, i64::try_from(at.column).ok()?))
}

/// Return the byte offset for a Rust span column, which counts Unicode characters.
pub(crate) fn offset(text: &str, start: (i64, i64), at: (i64, i64)) -> Option<usize> {
    let line = usize::try_from(at.0.checked_sub(start.0)?).ok()?;
    let column = if line == 0 {
        at.1.checked_sub(start.1)?
    } else {
        at.1
    };
    let column = usize::try_from(column).ok()?;
    let mut lines = text.split('\n');
    let skipped = lines
        .by_ref()
        .take(line)
        .map(|part| part.len() + 1)
        .sum::<usize>();
    let current = lines.next()?;
    let byte = current
        .char_indices()
        .map(|(index, _)| index)
        .chain([current.len()])
        .nth(column)?;
    skipped.checked_add(byte)
}

/// Test if a signature has a bounded excerpt and the parameter list has no opaque tokens.
pub(crate) fn signature_text(signature: &str, list: &str) -> bool {
    signature.len() <= MAX_SIGNATURE_BYTES && clear_tokens(list)
}

/// Bind the list to the name and its optional generic parameters.
pub(crate) fn parameter_list_follows(prefix: &str) -> bool {
    let prefix = prefix.trim();
    prefix.is_empty() || (prefix.starts_with('<') && prefix.ends_with('>') && type_tokens(prefix))
}

/// Test if a span ends before the optional `where` clause.
pub(crate) fn signature_tail(tail: &str) -> bool {
    let tail = tail.trim_start();
    tail.is_empty()
        || tail.strip_prefix("where").is_some_and(|after| {
            after.starts_with(|c: char| c.is_whitespace() || c == '/' || c == '\'')
        })
}

/// Test for comments and literals that can hide text in a signature claim.
fn clear_tokens(text: &str) -> bool {
    !["//", "/*", "\""].iter().any(|token| text.contains(token))
        && !text.match_indices('\'').any(|(index, _)| {
            let mut chars = text[index + 1..].chars();
            let first = chars.next();
            first == Some('\\') || (first.is_some() && chars.next() == Some('\''))
        })
}

/// Match a callee at its byte position in one complete source line.
pub(crate) fn call_line_matches(line: &str, column: i64, callee: &str) -> bool {
    line.len() <= MAX_CALL_LINE_BYTES
        && !line.contains('\n')
        && offset(line, (1, 0), (1, column))
            .and_then(|start| line.get(start..))
            .is_some_and(|text| text.starts_with(callee))
}

/// Keep a type span from consuming the comma of another parameter.
pub(crate) fn type_tokens(text: &str) -> bool {
    if text.is_empty() || !clear_tokens(text) {
        return false;
    }
    let mut groups = 0usize;
    let mut angles = 0usize;
    let mut previous = b' ';
    for token in text.bytes() {
        match token {
            b'(' | b'[' | b'{' => groups += 1,
            b')' | b']' | b'}' => groups = groups.saturating_sub(1),
            b'<' if groups == 0 => angles += 1,
            b'>' if groups == 0 && previous != b'-' => angles = angles.saturating_sub(1),
            b',' if groups == 0 && angles == 0 => return false,
            _ => {}
        }
        previous = token;
    }
    groups == 0 && angles == 0
}

/// Bind a single name with its optional pattern modifiers.
pub(crate) fn parameter_name(prefix: &str, name: &str) -> bool {
    if name.is_empty()
        || !name
            .strip_prefix("r#")
            .unwrap_or(name)
            .chars()
            .all(|character| character.is_alphanumeric() || character == '_')
    {
        return false;
    }
    let mut words = prefix.split_whitespace();
    let first = words.next();
    let bound = match first {
        Some("ref") => match words.next() {
            Some("mut") => words.next(),
            other => other,
        },
        Some("mut") => words.next(),
        other => other,
    };
    bound == Some(name) && words.next().is_none()
}
