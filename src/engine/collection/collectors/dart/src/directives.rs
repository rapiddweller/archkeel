// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Library, part, part-of, import and export directives from the Tree-sitter parse, with a
//! concern for each URI that is not a plain string.

use std::borrow::Cow;

use tree_sitter::Node;

use crate::syntax::{Combinator, Concern, ConcernKind, Directive, DirectiveKind};
use crate::tree::{
    first_identifier, first_in_walk, first_named_of, has_named_child_kind, named, named_all,
    named_children, named_in, text_children, Source,
};

/// The directives of the top level, sorted by their start byte.
pub(crate) fn directives(
    root: Node<'_>,
    source: &Source<'_>,
    concerns: &mut Vec<Concern>,
) -> Vec<Directive> {
    let mut result = Vec::new();
    for node in named_children(root) {
        match node.kind() {
            "library_name" => result.push(Directive::new(
                DirectiveKind::Library,
                source.span(node),
                named(node, "dotted_identifier_list").map(|name| text_children(name, source)),
            )),
            "part_directive" => {
                let target = literal_uri(named(node, "uri"), source);
                if target.is_none() {
                    concerns.push(unsupported(source, node, "Part URI is not a plain string."));
                }
                result.push(Directive::new(
                    DirectiveKind::Part,
                    source.span(node),
                    target,
                ));
            }
            "part_of_directive" => {
                let uri = named(node, "uri");
                let target = match uri {
                    Some(uri) => literal_uri(Some(uri), source),
                    None => named(node, "dotted_identifier_list")
                        .map(|name| text_children(name, source)),
                };
                if target.is_none() {
                    let message = "Part owner is not a literal or library name.";
                    concerns.push(unsupported(source, node, message));
                }
                let mut directive =
                    Directive::new(DirectiveKind::PartOf, source.span(node), target);
                directive.part_owner_is_uri = uri.is_some();
                result.push(directive);
            }
            "import_or_export" => {
                let kinds = ["library_import", "library_export"];
                if let Some(item) = named_children(node)
                    .into_iter()
                    .find(|item| kinds.contains(&item.kind()))
                {
                    result.push(library_directive(item, source, concerns));
                }
            }
            _ => {}
        }
    }
    result.sort_by_key(|item| item.span.start_byte);
    result
}

fn unsupported(source: &Source<'_>, node: Node<'_>, message: &str) -> Concern {
    Concern {
        kind: ConcernKind::UnsupportedDirective,
        message: message.to_owned(),
        span: source.span(node),
    }
}

/// `_library_directive`: an import or an export with its URIs, prefix and combinators.
fn library_directive(
    node: Node<'_>,
    source: &Source<'_>,
    concerns: &mut Vec<Concern>,
) -> Directive {
    let kind = if node.kind() == "library_import" {
        DirectiveKind::Import
    } else {
        DirectiveKind::Export
    };
    let spec = named(node, "import_specification")
        .or_else(|| named(node, "export_specification"))
        .unwrap_or(node);
    let uri = named(spec, "configurable_uri")
        .or_else(|| named(spec, "uri"))
        .or_else(|| first_in_walk(spec, &["configurable_uri"]));
    let primary_node = named_in(uri, "uri").or(uri);
    let primary = literal_uri(primary_node, source);
    let mut directive = Directive::new(kind, source.span(node), primary);
    directive.alternatives = conditional_uris(uri, source, concerns);
    if directive.target.is_none() {
        let message = "Import/export URI is not a plain string.";
        concerns.push(unsupported(source, node, message));
    }
    for item in named_all(Some(spec), "combinator") {
        let mode = match item.child(0).map(|first| source.text(first)).as_deref() {
            Some("show") => Combinator::Show,
            Some("hide") => Combinator::Hide,
            _ => {
                concerns.push(Concern {
                    kind: ConcernKind::SyntaxError,
                    message: "Dart combinator is not show or hide.".to_owned(),
                    span: source.span(item),
                });
                continue;
            }
        };
        let names: Vec<String> = named_children(item)
            .into_iter()
            .filter(|child| child.kind() == "identifier")
            .map(|child| source.text(child))
            .collect();
        directive.combinators.push((mode, names));
    }
    directive.prefix = match named(spec, "import_prefix") {
        Some(prefix) => first_identifier(Some(prefix), source),
        None => named_all(Some(spec), "identifier")
            .first()
            .map(|item| source.text(*item)),
    };
    directive
}

/// `_conditional_uris`: the `if (condition) 'uri'` alternatives of a configurable URI.
fn conditional_uris(
    uri: Option<Node<'_>>,
    source: &Source<'_>,
    concerns: &mut Vec<Concern>,
) -> Vec<String> {
    let configurable = uri.filter(|item| item.kind() == "configurable_uri");
    let mut alternatives = Vec::new();
    for choice in named_all(configurable, "configuration_uri") {
        let alternative =
            named(choice, "uri_test").and_then(|_| literal_uri(named(choice, "uri"), source));
        let Some(alternative) = alternative else {
            concerns.push(unsupported(
                source,
                choice,
                "Conditional URI is not literal.",
            ));
            continue;
        };
        alternatives.push(alternative);
    }
    alternatives
}

/// The decoded plain string of a URI node from its `string_literal` CST pieces.
fn literal_uri(node: Option<Node<'_>>, source: &Source<'_>) -> Option<String> {
    let node = node?;
    if node.has_error() {
        return None;
    }
    let string = if node.kind() == "string_literal" {
        node
    } else {
        first_named_of(node, &["string_literal"])?
    };
    let mut pieces = Vec::new();
    for piece in named_children(string) {
        if piece.is_extra() {
            continue;
        }
        pieces.push(decode_string_piece(piece, source)?);
    }
    (!pieces.is_empty()).then(|| pieces.concat())
}

/// Decode one `string_literal_*` or `raw_string_literal_*` CST node. Returns `None` for
/// interpolation, unknown escapes, surrogates or code points above U+10FFFF.
fn decode_string_piece(piece: Node<'_>, source: &Source<'_>) -> Option<String> {
    let (is_raw, quote) = match piece.kind() {
        "raw_string_literal_single_quotes" => (true, "'"),
        "raw_string_literal_double_quotes" => (true, "\""),
        "raw_string_literal_single_quotes_multiple" => (true, "'''"),
        "raw_string_literal_double_quotes_multiple" => (true, "\"\"\""),
        "string_literal_single_quotes" => (false, "'"),
        "string_literal_double_quotes" => (false, "\""),
        "string_literal_single_quotes_multiple" => (false, "'''"),
        "string_literal_double_quotes_multiple" => (false, "\"\"\""),
        _ => return None,
    };
    if piece.has_error() || (!is_raw && has_named_child_kind(piece, "template_substitution")) {
        return None;
    }
    let raw = source.text(piece);
    let body = if is_raw {
        raw.strip_prefix('r')?
    } else {
        raw.as_str()
    };
    let content = body.strip_prefix(quote)?.strip_suffix(quote)?;
    if is_raw {
        return Some(content.to_owned());
    }
    unescape(content).map(Cow::into_owned)
}

/// Unescape a non-raw Dart string body; returns `None` on unescaped `$` or invalid escapes.
fn unescape(content: &str) -> Option<Cow<'_, str>> {
    if !content.contains(['\\', '$']) {
        return Some(Cow::Borrowed(content));
    }
    let mut decoded = String::with_capacity(content.len());
    let mut rest = content;
    while let Some(c) = rest.chars().next() {
        if c == '$' {
            return None;
        }
        if c != '\\' {
            let run = rest.find(['\\', '$']).unwrap_or(rest.len());
            decoded.push_str(rest.get(..run)?);
            rest = rest.get(run..)?;
            continue;
        }
        let (value, used) = escape(rest.get(1..)?)?;
        decoded.push(value);
        rest = rest.get(used.saturating_add(1)..)?;
    }
    Some(Cow::Owned(decoded))
}

/// Decode one escape after its backslash: the character and the number of bytes it uses.
fn escape(text: &str) -> Option<(char, usize)> {
    let first = text.chars().next()?;
    let simple = match first {
        '\\' | '\'' | '"' | '$' => Some(first),
        'n' => Some('\n'),
        'r' => Some('\r'),
        't' => Some('\t'),
        'b' => Some('\u{8}'),
        'f' => Some('\u{c}'),
        'v' => Some('\u{b}'),
        _ => None,
    };
    if let Some(value) = simple {
        return Some((value, 1));
    }
    let digits = |from: usize, count: usize| -> Option<u32> {
        let part = text.get(from..from.saturating_add(count))?;
        if part.len() == count && part.bytes().all(|b| b.is_ascii_hexdigit()) {
            u32::from_str_radix(part, 16).ok()
        } else {
            None
        }
    };
    let (code, used) = match first {
        'x' => (digits(1, 2)?, 3),
        'u' if text.get(1..2) == Some("{") => {
            let count = text
                .get(2..)?
                .bytes()
                .take(7)
                .take_while(u8::is_ascii_hexdigit)
                .count();
            if !(1..=6).contains(&count)
                || text.get(count.saturating_add(2)..count.saturating_add(3)) != Some("}")
            {
                (digits(1, 4)?, 5)
            } else {
                (digits(2, count)?, count.saturating_add(3))
            }
        }
        'u' => (digits(1, 4)?, 5),
        _ => return None,
    };
    if code > 0x0010_FFFF {
        return None;
    }
    Some((char::from_u32(code)?, used))
}

#[cfg(test)]
#[path = "../tests/unit/directives_tests.rs"]
mod tests;
