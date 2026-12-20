// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The script entries that the collector can read from an HTML page (AD-2460).

use crate::page_documents::loads_document;

/// The length of `<script`.
const SCRIPT_TAG: usize = 7;

pub(crate) fn is_html(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".html") || lower.ends_with(".htm")
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum PageScript {
    Source {
        module: bool,
        url: String,
    },
    Inline {
        module: bool,
        prefix_lines: usize,
        body: std::ops::Range<usize>,
    },
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct PageScripts {
    pub(crate) loaded: Vec<(usize, PageScript)>,
    pub(crate) gaps: Vec<usize>,
    pub(crate) base_uncertain: bool,
    pub(crate) import_map: bool,
    pub(crate) admission_incomplete: bool,
    pub(crate) markup: Vec<std::ops::Range<usize>>,
    /// The start tags that can load another document into a context that reaches the page.
    pub(crate) documents: Vec<usize>,
}

/// Keep observed scripts even when another context cannot be classified.
pub(crate) fn script_sources(data: &[u8]) -> PageScripts {
    let lower = data.to_ascii_lowercase();
    let mut result = PageScripts {
        loaded: Vec::new(),
        gaps: Vec::new(),
        base_uncertain: false,
        import_map: false,
        admission_incomplete: false,
        markup: Vec::new(),
        documents: Vec::new(),
    };
    let mut at = 0;
    while let Some(start) = find(&lower, b"<", at) {
        if lower[start..].starts_with(b"<!--") {
            result.gaps.push(start);
            result.admission_incomplete = true;
            let Some(end) = find(&lower, b"-->", start + 4) else {
                break;
            };
            at = end + 3;
            continue;
        }
        if opens_document(&lower, start) {
            result.documents.push(start);
        }
        let context = [
            (b"<template".as_slice(), b"</template>".as_slice()),
            (b"<noscript", b"</noscript>"),
            (b"<svg", b"</svg>"),
            (b"<math", b"</math>"),
            (b"<style", b"</style>"),
            (b"<textarea", b"</textarea>"),
            (b"<title", b"</title>"),
            (b"<iframe", b"</iframe>"),
            (b"<object", b"</object>"),
        ]
        .into_iter()
        .find(|(open, _)| tag_at(&lower, start, open));
        if let Some((open, close)) = context {
            result.gaps.push(start);
            let Some(end) = context_end(&lower, start, open, close) else {
                result.admission_incomplete = true;
                break;
            };
            let bounded = if matches!(open, b"<style" | b"<title") {
                find(&lower, &close[..close.len() - 1], start) == Some(end - close.len())
            } else {
                open == b"<svg" && bounded_svg(&lower, start, end, &mut result.markup)
            };
            if let Some(tag_close) = tag_end(&lower, start + open.len()) {
                result.markup.push(start..tag_close + 1);
            }
            if !bounded {
                result.admission_incomplete = true;
            }
            at = end;
            continue;
        }
        if tag_at(&lower, start, b"<base") {
            result.gaps.push(start);
            result.base_uncertain = true;
        }
        if [b"<plaintext".as_slice(), b"<xmp", b"<noembed", b"<noframes"]
            .iter()
            .any(|tag| tag_at(&lower, start, tag))
        {
            result.gaps.push(start);
            result.admission_incomplete = true;
            break;
        }
        let next = if tag_at(&lower, start, b"<script") {
            script_element(data, &lower, start, &mut result)
        } else if !lower
            .get(start + 1)
            .is_some_and(|byte| byte.is_ascii_alphabetic() || matches!(byte, b'/' | b'!' | b'?'))
        {
            Some(start)
        } else {
            tag_end(&lower, start + 1)
        };
        let Some(end_tag) = next else {
            result.gaps.push(start);
            result.admission_incomplete = true;
            break;
        };
        if tag_at(&lower, start, b"<script") {
            if let Some(close) = tag_end(&lower, start + SCRIPT_TAG) {
                result.markup.push(start..close + 1);
            }
        } else {
            result.markup.push(start..end_tag + 1);
        }
        at = end_tag + 1;
    }
    result
}

/// True when the start tag at `start` can load another document (AD-4460).
fn opens_document(lower: &[u8], start: usize) -> bool {
    if !lower.get(start + 1).is_some_and(u8::is_ascii_alphabetic) {
        return false;
    }
    let Some(close) = tag_end(lower, start + 1) else {
        return false;
    };
    let tag = &lower[start + 1..close];
    let name = tag
        .iter()
        .position(|byte| byte.is_ascii_whitespace() || *byte == b'/')
        .unwrap_or(tag.len());
    loads_document(&tag[..name], &attributes(&tag[name..]))
}

fn bounded_svg(
    data: &[u8],
    start: usize,
    end: usize,
    markup: &mut Vec<std::ops::Range<usize>>,
) -> bool {
    let Some(open_end) = tag_end(data, start + 4) else {
        return false;
    };
    if !safe_attribute_names(&attributes(&data[start + 4..open_end])) {
        return false;
    }
    let Some(close) = end.checked_sub(b"</svg>".len()) else {
        return false;
    };
    let mut at = open_end + 1;
    let mut stack: Vec<&[u8]> = Vec::new();
    while at < close {
        if data[at].is_ascii_whitespace() {
            at += 1;
            continue;
        }
        if data[at..].starts_with(b"<!--") {
            let Some(comment_end) = find(data, b"-->", at + 4) else {
                return false;
            };
            if comment_end >= close
                || find(&data[at + 4..comment_end], b"--", 0).is_some()
                || data[at + 4..comment_end].contains(&b'<')
            {
                return false;
            }
            at = comment_end + 3;
            continue;
        }
        let Some(next) = svg_tag(data, at, close, &mut stack) else {
            return false;
        };
        markup.push(at..next);
        at = next;
    }
    stack.is_empty()
}

fn svg_tag<'a>(
    data: &'a [u8],
    at: usize,
    close: usize,
    stack: &mut Vec<&'a [u8]>,
) -> Option<usize> {
    if data[at] != b'<' {
        return None;
    }
    let closing = data.get(at + 1) == Some(&b'/');
    let name_start = at + 1 + usize::from(closing);
    let mut name_end = name_start;
    while data.get(name_end).is_some_and(u8::is_ascii_alphanumeric) {
        name_end += 1;
    }
    let name = &data[name_start..name_end];
    if !matches!(
        name,
        b"svg"
            | b"g"
            | b"defs"
            | b"marker"
            | b"path"
            | b"rect"
            | b"circle"
            | b"line"
            | b"ellipse"
            | b"polyline"
            | b"polygon"
    ) {
        return None;
    }
    let tag_close = tag_end(data, name_end)?;
    if tag_close >= close {
        return None;
    }
    let trailing = &data[name_end..tag_close];
    if closing {
        if !trailing.iter().all(u8::is_ascii_whitespace) || stack.pop() != Some(name) {
            return None;
        }
    } else {
        let self_closing = trailing.last() == Some(&b'/');
        let attributes_end = trailing.len() - usize::from(self_closing);
        if !safe_attribute_names(&attributes(&trailing[..attributes_end])) {
            return None;
        }
        if !self_closing {
            stack.push(name);
        }
    }
    Some(tag_close + 1)
}

fn context_end(data: &[u8], start: usize, open: &[u8], close: &[u8]) -> Option<usize> {
    let mut at = tag_end(data, start + open.len())? + 1;
    if matches!(
        open,
        b"<noscript" | b"<style" | b"<textarea" | b"<title" | b"<iframe"
    ) {
        return find(data, close, at).map(|end| end + close.len());
    }
    let mut depth = 1;
    while let Some(next) = find(data, b"<", at) {
        if data[next..].starts_with(close) {
            depth -= 1;
            if depth == 0 {
                return Some(next + close.len());
            }
        } else if tag_at(data, next, open) {
            depth += 1;
        }
        at = if data[next..].starts_with(b"<!--") {
            find(data, b"-->", next + 4)? + 3
        } else if tag_at(data, next, b"<script") {
            let body = tag_end(data, next + SCRIPT_TAG)? + 1;
            let end = script_end(data, body)?;
            tag_end(data, end + SCRIPT_TAG + 1)? + 1
        } else if [
            b"<style".as_slice(),
            b"<title",
            b"<textarea",
            b"<noscript",
            b"<iframe",
            b"<xmp",
            b"<plaintext",
            b"<noembed",
            b"<noframes",
        ]
        .iter()
        .any(|tag| tag_at(data, next, tag))
        {
            // A close marker in a nested raw-text element cannot close the outer element.
            return None;
        } else {
            tag_end(data, next + 1)? + 1
        };
    }
    None
}

fn tag_at(data: &[u8], start: usize, tag: &[u8]) -> bool {
    data[start..].starts_with(tag)
        && data
            .get(start + tag.len())
            .is_some_and(|b| b.is_ascii_whitespace() || matches!(b, b'>' | b'/'))
}

fn script_element(
    data: &[u8],
    lower: &[u8],
    start: usize,
    result: &mut PageScripts,
) -> Option<usize> {
    let after = start + SCRIPT_TAG;
    let close = tag_end(lower, after)?;
    let end = script_end(lower, close + 1)?;
    let end_tag = tag_end(lower, end + SCRIPT_TAG + 1)?;
    let lower_attrs = attributes(&lower[after..close]);
    if !safe_attribute_names(&lower_attrs) {
        result.admission_incomplete = true;
    }
    result.import_map |= lower_attrs
        .iter()
        .any(|(name, value)| *name == b"type" && *value == b"importmap");
    let ordinary = !lower_attrs.iter().any(|(name, _)| *name == b"nomodule");
    let Some(module) = script_type(&lower_attrs).filter(|_| ordinary) else {
        result.gaps.push(start);
        if !lower_attrs
            .iter()
            .any(|(name, value)| *name == b"type" && *value == b"application/json")
        {
            result.admission_incomplete = true;
        }
        return Some(end_tag);
    };
    let attrs = attributes(&data[after..close]);
    let script = if let Some((_, value)) = attrs
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(b"src"))
    {
        let Ok(url) = std::str::from_utf8(value) else {
            result.gaps.push(start);
            result.admission_incomplete = true;
            return Some(end_tag);
        };
        PageScript::Source {
            module,
            url: url.to_owned(),
        }
    } else {
        let prefix_lines = data[start..=close].iter().filter(|&&b| b == b'\n').count();
        PageScript::Inline {
            module,
            prefix_lines,
            body: close + 1..end,
        }
    };
    result.loaded.push((start, script));
    Some(end_tag)
}

fn safe_attribute_names(attributes: &[(&[u8], &[u8])]) -> bool {
    let mut names = std::collections::BTreeSet::new();
    attributes.iter().all(|(name, _)| {
        !name.is_empty()
            && name.iter().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b':' | b'.')
            })
            && names.insert(*name)
    })
}

fn script_end(data: &[u8], mut from: usize) -> Option<usize> {
    let body = from;
    while let Some(end) = find(data, b"</script", from) {
        from = end + SCRIPT_TAG + 1;
        if data
            .get(from)
            .is_some_and(|b| b.is_ascii_whitespace() || matches!(b, b'>' | b'/'))
        {
            let escaped = find(&data[..end], b"<!--", body)
                .is_some_and(|at| find(&data[..end], b"<script", at + 4).is_some());
            return (!escaped).then_some(end);
        }
    }
    None
}

/// The script type of an element: `Some(true)` for a module, `Some(false)` for a classic script,
/// `None` for data or a template.
fn script_type(attributes: &[(&[u8], &[u8])]) -> Option<bool> {
    let Some((_, value)) = attributes.iter().find(|(name, _)| *name == b"type") else {
        return Some(false);
    };
    match *value {
        b"module" => Some(true),
        b""
        | b"text/javascript"
        | b"application/javascript"
        | b"text/ecmascript"
        | b"application/ecmascript" => Some(false),
        _ => None,
    }
}

fn tag_end(data: &[u8], from: usize) -> Option<usize> {
    let mut quote = None;
    let mut value = false;
    let mut unquoted = false;
    for (offset, &byte) in data.get(from..)?.iter().enumerate() {
        if let Some(open) = quote {
            if open == byte {
                quote = None;
            }
        } else if byte == b'>' {
            return Some(from + offset);
        } else if unquoted {
            unquoted = !byte.is_ascii_whitespace();
        } else if value {
            if matches!(byte, b'\'' | b'"') {
                quote = Some(byte);
                value = false;
            } else if !byte.is_ascii_whitespace() {
                value = false;
                unquoted = true;
            }
        } else if byte == b'=' {
            value = true;
        }
    }
    None
}

fn attributes(data: &[u8]) -> Vec<(&[u8], &[u8])> {
    let mut result = Vec::new();
    let mut at = 0;
    while at < data.len() {
        while at < data.len() && (data[at].is_ascii_whitespace() || data[at] == b'/') {
            at += 1;
        }
        let start = at;
        while at < data.len() && !data[at].is_ascii_whitespace() && data[at] != b'=' {
            at += 1;
        }
        if start == at {
            at += 1;
            continue;
        }
        let name = &data[start..at];
        while at < data.len() && data[at].is_ascii_whitespace() {
            at += 1;
        }
        let mut value = &data[at..at];
        if data.get(at) == Some(&b'=') {
            at += 1;
            while at < data.len() && data[at].is_ascii_whitespace() {
                at += 1;
            }
            let quote = data.get(at).copied().filter(|b| matches!(b, b'\'' | b'"'));
            if quote.is_some() {
                at += 1;
            }
            let start = at;
            while at < data.len()
                && quote.map_or(!data[at].is_ascii_whitespace(), |q| data[at] != q)
            {
                at += 1;
            }
            value = &data[start..at];
            if quote.is_some() && at < data.len() {
                at += 1;
            }
        }
        result.push((name, value));
    }
    result
}

fn find(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    haystack
        .get(from..)?
        .windows(<[u8]>::len(needle))
        .position(|window| window == needle)
        .map(|at| at + from)
}

#[cfg(test)]
#[path = "../tests/unit/outside_page_tests.rs"]
mod tests;
