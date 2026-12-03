// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The script entries that the collector can read from an HTML page (AD-2460).

/// The length of `<script`.
const SCRIPT_TAG: usize = 7;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum PageScript {
    Source {
        module: bool,
        url: String,
    },
    Inline {
        module: bool,
        code: Vec<u8>,
        body: std::ops::Range<usize>,
    },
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
        .find(|(open, _)| tag_at(&lower, start, open));
        if let Some((open, close)) = context {
            result.gaps.push(start);
            let Some(end) = context_end(&lower, start, open, close) else {
                break;
            };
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
            break;
        };
        at = end_tag + 1;
    }
    result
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
    result.import_map |= lower_attrs
        .iter()
        .any(|(name, value)| *name == b"type" && *value == b"importmap");
    let ordinary = !lower_attrs.iter().any(|(name, _)| *name == b"nomodule");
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
        PageScript::Inline {
            module,
            code,
            body: close + 1..end,
        }
    };
    result.loaded.push((start, script));
    Some(end_tag)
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
    fn inline_script_body_is_the_exact_page_byte_range() {
        let page = b"<script\n type='text/javascript'>let x = 1;</script>";
        let scripts = script_sources(page);
        let [(_, PageScript::Inline { code, body, .. })] = scripts.loaded.as_slice() else {
            panic!("expected one inline script");
        };
        assert_eq!(&page[body.clone()], b"let x = 1;");
        assert_eq!(code, b"\nlet x = 1;");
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
        let page = br#"<template><template><script>"</template>";</script>
            <script src='other.js'></script></template></template><script src='boot.js'></script>"#;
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
