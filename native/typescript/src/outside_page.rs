// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The script entries that the collector can read from an HTML page (AD-2460).

/// The length of `<script`.
const SCRIPT_TAG: usize = 7;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum PageScript {
    Source { module: bool, url: String },
    Inline { module: bool, code: Vec<u8> },
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct PageScripts {
    pub(crate) loaded: Vec<(usize, PageScript)>,
    pub(crate) gaps: Vec<usize>,
    pub(crate) base_uncertain: bool,
    pub(crate) import_map: bool,
}

/// Keep observed scripts even when another context cannot be classified.
pub(crate) fn script_sources(data: &[u8]) -> PageScripts {
    let lower = data.to_ascii_lowercase();
    let mut result = PageScripts {
        loaded: Vec::new(),
        gaps: Vec::new(),
        base_uncertain: false,
        import_map: false,
    };
    let mut at = 0;
    while let Some(start) = find(&lower, b"<", at) {
        if lower[start..].starts_with(b"<!--") {
            result.gaps.push(start);
            let Some(end) = find(&lower, b"-->", start + 4) else {
                break;
            };
            at = end + 3;
            continue;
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
        .find(|(open, _)| lower[start..].starts_with(open));
        if let Some((open, close)) = context {
            result.gaps.push(start);
            let Some(end) = find(&lower, close, start + open.len()) else {
                break;
            };
            if find(&lower, open, start + open.len()).is_some_and(|nested| nested < end) {
                break;
            }
            at = end + close.len();
            continue;
        }
        if lower[start..].starts_with(b"<base") {
            result.gaps.push(start);
            result.base_uncertain = true;
        }
        if [b"<plaintext".as_slice(), b"<xmp", b"<noembed", b"<noframes"]
            .iter()
            .any(|tag| lower[start..].starts_with(tag))
        {
            result.gaps.push(start);
            break;
        }
        let next = if tag_at(&lower, start, b"<script") {
            script_element(data, &lower, start, &mut result)
        } else {
            tag_end(&lower, start + 1)
        };
        let Some(end_tag) = next else {
            result.gaps.push(start);
            break;
        };
        at = end_tag + 1;
    }
    result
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
    result.import_map |= lower_attrs
        .iter()
        .any(|(name, value)| *name == b"type" && *value == b"importmap");
    let ordinary = !lower_attrs.iter().any(|(name, value)| {
        *name == b"nomodule" || (*name == b"type" && matches!(*value, b"text/jsx" | b"text/babel"))
    });
    let Some(module) = script_type(&lower_attrs).filter(|_| ordinary) else {
        result.gaps.push(start);
        return Some(end_tag);
    };
    let attrs = attributes(&data[after..close]);
    let script = if let Some((_, value)) = attrs
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(b"src"))
    {
        let Ok(url) = std::str::from_utf8(value) else {
            result.gaps.push(start);
            return Some(end_tag);
        };
        PageScript::Source {
            module,
            url: url.to_owned(),
        }
    } else {
        let mut code: Vec<_> = data[start..=close]
            .iter()
            .copied()
            .filter(|b| *b == b'\n')
            .collect();
        code.extend_from_slice(&data[close + 1..end]);
        PageScript::Inline { module, code }
    };
    result.loaded.push((start, script));
    Some(end_tag)
}

fn script_end(data: &[u8], mut from: usize) -> Option<usize> {
    while let Some(end) = find(data, b"</script", from) {
        from = end + SCRIPT_TAG + 1;
        if data
            .get(from)
            .is_some_and(|b| b.is_ascii_whitespace() || matches!(b, b'>' | b'/'))
        {
            return Some(end);
        }
    }
    None
}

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

#[cfg(test)]
mod tests {
    use super::{script_sources, PageScript};

    fn loaded(page: &[u8]) -> Vec<PageScript> {
        script_sources(page)
            .loaded
            .into_iter()
            .map(|(_, script)| script)
            .collect()
    }

    #[test]
    fn script_urls_keep_case() {
        let page =
            br#"<script SRC="../Boot.js"></script><script type="module" src="App.js"></script>"#;
        assert_eq!(
            loaded(page),
            vec![
                PageScript::Source {
                    module: false,
                    url: "../Boot.js".to_owned()
                },
                PageScript::Source {
                    module: true,
                    url: "App.js".to_owned()
                }
            ]
        );
    }

    #[test]
    fn incomplete_script_is_unresolved() {
        assert!(!script_sources(b"<script src='x.js'").gaps.is_empty());
        assert!(!script_sources(b"<script src='x.js'>").gaps.is_empty());
    }

    #[test]
    fn a_script_in_a_comment_is_a_gap() {
        assert!(!script_sources(b"<!-- <script src='x.js'></script> -->")
            .gaps
            .is_empty());
    }

    #[test]
    fn a_script_in_a_template_is_a_gap() {
        assert!(
            !script_sources(b"<template><script src='x.js'></script></template>")
                .gaps
                .is_empty()
        );
    }

    #[test]
    fn a_script_in_noscript_is_a_gap() {
        assert!(
            !script_sources(b"<noscript><script src='x.js'></script></noscript>")
                .gaps
                .is_empty()
        );
    }

    #[test]
    fn a_script_in_foreign_content_is_a_gap() {
        assert!(!script_sources(b"<svg><script src='x.js'></script></svg>")
            .gaps
            .is_empty());
        assert!(
            !script_sources(b"<math><script src='x.js'></script></math>")
                .gaps
                .is_empty()
        );
    }

    #[test]
    fn a_non_javascript_type_is_a_gap() {
        assert!(
            !script_sources(b"<script type='application/json' src='x.js'></script>")
                .gaps
                .is_empty()
        );
    }

    #[test]
    fn an_inline_script_is_loaded() {
        let scripts = script_sources(b"<script>globalThis.x = 1;</script>");
        assert!(matches!(
            scripts.loaded.as_slice(),
            [(_, PageScript::Inline { module: false, .. })]
        ));
        assert!(scripts.gaps.is_empty());
    }

    #[test]
    fn a_script_in_an_attribute_is_not_loaded() {
        let page = br#"<div data-code="<script src='unrelated.js'></script>"></div>"#;
        assert!(script_sources(page).loaded.is_empty());
    }

    #[test]
    fn a_proven_load_and_an_uncertain_context_are_both_recorded() {
        let page =
            b"<script src='boot.js'></script><template><script src='other.js'></script></template>";
        let scripts = script_sources(page);
        assert_eq!(
            loaded(page),
            vec![PageScript::Source {
                module: false,
                url: "boot.js".to_owned()
            }]
        );
        assert_eq!(scripts.gaps.len(), 1);
    }

    #[test]
    fn an_uncertain_context_does_not_hide_a_later_load() {
        let page =
            b"<template><script src='other.js'></script></template><script src='boot.js'></script>";
        let scripts = script_sources(page);
        assert_eq!(
            loaded(page),
            vec![PageScript::Source {
                module: false,
                url: "boot.js".to_owned()
            }]
        );
        assert_eq!(scripts.gaps.len(), 1);
    }

    #[test]
    fn a_comment_gap_does_not_hide_a_later_script() {
        let page = b"<!-- <script src='ignored.js'></script> --><script src='boot.js'></script>";
        let scripts = script_sources(page);
        assert_eq!(
            loaded(page),
            vec![PageScript::Source {
                module: false,
                url: "boot.js".to_owned()
            }]
        );
        assert_eq!(scripts.gaps.len(), 1);
    }
}
