// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The inline scripts of a page outside the scan roots that the repository guard reads (#1546).

/// The length of `<script`.
const SCRIPT_TAG: usize = 7;

/// The inline scripts of a page that run as JavaScript, each with a flag for `type="module"` and
/// with every byte outside the script blanked (a line end stays), so the lines stay the lines of
/// the page. A script with `src` holds no code of the page.
pub(crate) fn inline_scripts(data: &[u8]) -> Vec<(bool, Vec<u8>)> {
    let lower = data.to_ascii_lowercase();
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(start) = find(&lower, b"<script", at) {
        let after = start + SCRIPT_TAG;
        let Some(close) = tag_end(&lower, after) else {
            break;
        };
        let attributes = attributes(&lower[after..close]);
        let end = find(&lower, b"</script", close).unwrap_or(<[u8]>::len(data));
        at = end.max(close + 1);
        let tag = lower
            .get(after)
            .is_some_and(|b| b.is_ascii_whitespace() || *b == b'>');
        let kind = script_type(&attributes);
        if !tag || attributes.iter().any(|(name, _)| *name == b"src") || kind.is_none() {
            continue;
        }
        let mut program: Vec<u8> = data
            .iter()
            .map(|b| if *b == b'\n' { b'\n' } else { b' ' })
            .collect();
        if let (Some(slot), Some(code)) =
            (program.get_mut(close + 1..end), data.get(close + 1..end))
        {
            slot.copy_from_slice(code);
        }
        Vec::push(&mut found, (kind == Some(true), program));
    }
    found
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
        | b"application/ecmascript"
        | b"text/jsx"
        | b"text/babel" => Some(false),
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
