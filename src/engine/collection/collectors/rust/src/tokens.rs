// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Paths inside a token stream: the body of a macro call or of an attribute.
//!
//! A macro body is not Rust syntax, so `syn` cannot parse it. The scan reads `a::b::c` chains of
//! identifiers and, in an attribute, a string that is only such a path.

use std::collections::BTreeSet;

use proc_macro2::{Delimiter, Spacing, Span, TokenStream, TokenTree};

use crate::definitions::CallSyntax;

/// The name of an identifier as the compiler compares it: a raw identifier `r#name` is `name`.
pub(crate) fn plain(ident: &impl std::fmt::Display) -> String {
    let text = ident.to_string();
    text.strip_prefix("r#")
        .map_or_else(|| text.clone(), str::to_owned)
}

/// A written path: its identifiers and the span of the first one.
#[derive(Clone, Debug)]
pub(crate) struct Chain {
    pub names: Vec<String>,
    pub span: Span,
    /// The path starts with `::`, so its first name is a crate and never a local item.
    pub absolute: bool,
    /// The first name follows `$` and needs a macro substitution.
    pub metavariable: bool,
}

impl Chain {
    /// A parameter of the macro or a group is a part of the path. `$crate` is no parameter.
    pub(crate) fn unread(&self) -> bool {
        (self.names.first()).is_none_or(|name| self.metavariable && name != "crate")
    }
}

/// The nesting of groups that the scan follows. A deeper stream is cut off: its inner paths are
/// not read, so the caller reports the cut as a concern.
pub(crate) const MAX_DEPTH: usize = 64;

/// Each `a::b` chain (two names or more) in `stream`, in source order.
/// The result is `None` when the stream nests deeper than `MAX_DEPTH`. In an `attribute`, a lint
/// list (`allow(...)`, `expect(...)`) holds lint names, not paths of the file: its group is skipped.
pub(crate) fn chains(stream: TokenStream, attribute: bool) -> Option<Vec<Chain>> {
    let mut found = Vec::new();
    collect(stream, 0, attribute, &mut found).then_some(found)
}

/// The rest of a token stream after one token.
type Rest = std::iter::Peekable<proc_macro2::token_stream::IntoIter>;

/// Each identifier in `stream`, in any group that the scan follows.
pub(crate) fn words(stream: TokenStream, depth: usize, found: &mut BTreeSet<String>) {
    if depth > MAX_DEPTH {
        return;
    }
    for token in stream {
        match token {
            TokenTree::Group(group) => words(group.stream(), depth + 1, found),
            TokenTree::Ident(word) => {
                found.insert(plain(&word));
            }
            _ => {}
        }
    }
}

fn is_brace(token: &TokenTree) -> bool {
    matches!(token, TokenTree::Group(group) if group.delimiter() == Delimiter::Brace)
}

pub(crate) fn is_punct(token: &TokenTree, ch: char) -> bool {
    matches!(token, TokenTree::Punct(punct) if punct.as_char() == ch)
}

pub(crate) const LINTS: [&str; 5] = ["allow", "warn", "deny", "forbid", "expect"];

fn collect(stream: TokenStream, depth: usize, attribute: bool, found: &mut Vec<Chain>) -> bool {
    if depth > MAX_DEPTH {
        return false;
    }
    let mut tokens = stream.into_iter().peekable();
    let mut colons = 0_u8;
    let mut dollar = false;
    while let Some(token) = tokens.next() {
        let before = colons;
        colons = 0;
        let metavariable = std::mem::replace(&mut dollar, is_punct(&token, '$'));
        match token {
            // `crate::$name` and `crate::{a, b}`: the names before the `::` are not the whole path.
            end if before >= 2 && (is_punct(&end, '$') || is_brace(&end)) => found.push(Chain {
                names: Vec::new(),
                span: end.span(),
                absolute: false,
                metavariable: is_punct(&end, '$'),
            }),
            TokenTree::Group(group) => {
                // `$($path)::+` hides path segments behind a macro repetition separator.
                if metavariable
                    && group.delimiter() == Delimiter::Parenthesis
                    && after_colons(&mut tokens.clone()).is_some()
                {
                    found.push(Chain {
                        names: Vec::new(),
                        span: group.span(),
                        absolute: false,
                        metavariable: true,
                    });
                }
                if !collect(group.stream(), depth + 1, attribute, found) {
                    return false;
                }
            }
            TokenTree::Punct(punct) if punct.as_char() == ':' => colons = before.saturating_add(1),
            TokenTree::Ident(first) if attribute && skips_group(&first, tokens.peek()) => {
                tokens.next();
            }
            TokenTree::Ident(first) => {
                let mut names = vec![plain(&first)];
                while let Some(name) = separator_then_name(&mut tokens) {
                    names.push(name);
                }
                if names.len() > 1
                    || (metavariable
                        && names[0] != "crate"
                        && after_colons(&mut tokens.clone()).is_some())
                {
                    found.push(Chain {
                        names,
                        span: first.span(),
                        absolute: before >= 2,
                        metavariable,
                    });
                }
            }
            _ => {}
        }
    }
    true
}

/// A call or a path that macro tokens write: its names and its syntax.
pub(crate) struct TokenCall {
    pub names: Vec<String>,
    pub span: Span,
    pub syntax: CallSyntax,
}

/// Each written call and path in `stream`, in any group that the scan follows.
pub(crate) fn written_calls(
    stream: TokenStream,
    depth: usize,
    found: &mut Vec<TokenCall>,
) -> syn::Result<()> {
    if depth > MAX_DEPTH {
        return Ok(());
    }
    use syn::parse::{ParseStream, Parser};
    // Macro input can mix arbitrary tokens with Rust paths. Ask syn about each path
    // without consuming its type arguments: they can contain calls of their own.
    let scan = |input: ParseStream<'_>| {
        let mut dots = 0_u8;
        let mut path_end = input.cursor();
        while !input.is_empty() {
            let method = std::mem::take(&mut dots);
            // Do not emit a second call for a suffix of the same path.
            if input.cursor() < path_end && input.peek(syn::Token![::]) {
                input.parse::<syn::Token![::]>()?;
                input.parse::<TokenTree>()?;
                continue;
            }
            let start = input.fork();
            match input.parse::<TokenTree>()? {
                TokenTree::Group(group) => written_calls(group.stream(), depth + 1, found)?,
                TokenTree::Punct(punct) if punct.as_char() == '.' => {
                    dots = method.saturating_add(1)
                }
                token if matches!(token, TokenTree::Ident(_)) || is_punct(&token, '<') => {
                    found.extend(token_call(&start, &mut path_end, method, token.span()));
                }
                _ => {}
            }
        }
        Ok(())
    };
    scan.parse2(stream)
}

fn token_call<'a>(
    start: &syn::parse::ParseBuffer<'a>,
    path_end: &mut syn::buffer::Cursor<'a>,
    method: u8,
    span: Span,
) -> Option<TokenCall> {
    let path = start.parse::<syn::ExprPath>().ok()?;
    if *path_end < start.cursor() {
        *path_end = start.cursor();
    }
    let holder = path.qself.as_ref().and_then(|q| match q.ty.as_ref() {
        syn::Type::Path(ty) if q.position == 0 => Some(&ty.path.segments),
        _ => None,
    });
    let names: Vec<_> = holder
        .into_iter()
        .flatten()
        .chain(&path.path.segments)
        .map(|s| plain(&s.ident))
        .collect();
    let call = start.peek(syn::token::Paren);
    let syntax = if start.peek(syn::Token![!])
        && (start.peek2(syn::token::Paren)
            || start.peek2(syn::token::Brace)
            || start.peek2(syn::token::Bracket))
    {
        CallSyntax::Macro(names.last().cloned())
    } else if method == 1 && call {
        CallSyntax::Method(None)
    } else if method != 1 && (names.len() > 1 || path.qself.is_some() || call) {
        CallSyntax::Function(names.last().cloned())
    } else {
        return None;
    };
    Some(TokenCall {
        names,
        span,
        syntax,
    })
}

fn skips_group(name: &proc_macro2::Ident, next: Option<&TokenTree>) -> bool {
    LINTS.contains(&plain(name).as_str()) && matches!(next, Some(TokenTree::Group(_)))
}

fn after_colons(tokens: &mut Rest) -> Option<()> {
    let first = tokens.next()?;
    let joint = matches!(&first, TokenTree::Punct(p) if p.spacing() == Spacing::Joint);
    (joint && is_punct(&first, ':') && is_punct(&tokens.next()?, ':')).then_some(())
}

/// Take `::` and the identifier after it, or take nothing.
fn separator_then_name(tokens: &mut Rest) -> Option<String> {
    let mut ahead = tokens.clone();
    after_colons(&mut ahead)?;
    let TokenTree::Ident(name) = ahead.next()? else {
        return None;
    };
    *tokens = ahead;
    Some(plain(&name))
}

/// The keys whose string value is a message or a name, never a path: `deprecated(note = ...)`,
/// `since`, `should_panic(expected = ...)`, `rename`, `alias`, `doc`, and the text keys of help.
/// A string under any other key is read as a path, because the crates that read attributes (serde,
/// serde_with, schemars, validator, derivative, ...) take paths under keys that no list can name.
pub(crate) const MESSAGE_KEYS: [&str; 18] = [
    "note",
    "since",
    "reason",
    "message",
    "expecting",
    "expected",
    "rename",
    "alias",
    "doc",
    "help",
    "about",
    "long_about",
    "description",
    "comment",
    "must_use",
    "deprecated",
    "ignore",
    "path",
];

/// The paths in the strings of a token stream that are not under a `MESSAGE_KEYS` key.
///
/// A string can hold a whole path (`"crate::codec"`) or a bound (`"T: a::B"`), so the text is read
/// as tokens, like the body of a macro. A text with `::` that does not read as tokens, or that
/// nests too deep, makes the result `None`: the caller reports it, and never drops a path silently.
pub(crate) fn string_paths(
    stream: TokenStream,
    depth: usize,
    found: &mut Vec<Chain>,
) -> Option<()> {
    if depth > MAX_DEPTH {
        return None;
    }
    let mut key: Option<String> = None;
    let mut armed = false;
    for token in stream {
        match token {
            TokenTree::Group(group) => {
                (key, armed) = (None, false);
                string_paths(group.stream(), depth + 1, found)?;
            }
            TokenTree::Ident(name) => (key, armed) = (Some(plain(&name)), false),
            TokenTree::Punct(punct) if punct.as_char() == '=' => armed = key.is_some(),
            TokenTree::Literal(literal) => {
                let holds_path = armed
                    && key
                        .as_deref()
                        .is_some_and(|name| !MESSAGE_KEYS.contains(&name));
                (key, armed) = (None, false);
                if holds_path {
                    read_string(&literal, found)?;
                }
            }
            _ => (key, armed) = (None, false),
        }
    }
    Some(())
}

/// The paths in one string literal; `None` when the text has `::` and does not read.
fn read_string(literal: &proc_macro2::Literal, found: &mut Vec<Chain>) -> Option<()> {
    let Ok(text) = syn::parse_str::<syn::LitStr>(&literal.to_string()) else {
        return Some(());
    };
    read_value(&text.value(), literal.span(), found)
}

/// The paths in the text of a string under a key that holds paths. A text with `::` reads as
/// tokens, and `None` means that it does not read. A text that is one name (`with =
/// "humantime_serde"`) is a path of one segment: the caller decides whether it names a crate.
pub(crate) fn read_value(value: &str, span: Span, found: &mut Vec<Chain>) -> Option<()> {
    if value.contains("::") {
        for mut chain in chains(value.parse::<TokenStream>().ok()?, false)? {
            chain.span = span;
            found.push(chain);
        }
    } else if is_name(value) {
        let names = vec![plain(&value)];
        found.push(Chain {
            names,
            span,
            absolute: false,
            metavariable: false,
        });
    }
    Some(())
}

fn is_name(text: &str) -> bool {
    let mut characters = text.chars();
    characters
        .next()
        .is_some_and(|first| first == '_' || first.is_ascii_alphabetic())
        && characters.all(|next| next == '_' || next.is_ascii_alphanumeric())
}

/// Split a token stream at top-level commas.
pub(crate) fn split_commas(stream: TokenStream) -> Vec<Vec<TokenTree>> {
    let mut parts = vec![Vec::new()];
    for token in stream {
        if matches!(&token, TokenTree::Punct(punct) if punct.as_char() == ',') {
            parts.push(Vec::new());
        } else if let Some(last) = parts.last_mut() {
            last.push(token);
        }
    }
    parts.retain(|part| !part.is_empty());
    parts
}

/// The identifier that starts a token list, as text.
pub(crate) fn first_name(tokens: &[TokenTree]) -> Option<String> {
    match tokens.first()? {
        TokenTree::Ident(name) => Some(plain(name)),
        _ => None,
    }
}

#[cfg(test)]
#[path = "../tests/unit/tokens_tests.rs"]
mod tests;
