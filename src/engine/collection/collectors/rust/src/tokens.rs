// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Paths inside a token stream: the body of a macro call or of an attribute.
//!
//! A macro body is not Rust syntax, so `syn` cannot parse it. The scan reads `a::b::c` chains of
//! identifiers and, in an attribute, a string that is only such a path.

use std::collections::BTreeSet;

use proc_macro2::{Delimiter, Spacing, Span, TokenStream, TokenTree};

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

/// The nesting of groups that the scan follows. A deeper stream is cut off: its inner paths are
/// not read, so the caller reports the cut as a concern.
pub(crate) const MAX_DEPTH: usize = 64;

/// Each `a::b` chain (two names or more) in `stream`, in source order.
/// The result is `None` when the stream nests deeper than `MAX_DEPTH`.
pub(crate) fn chains(stream: TokenStream) -> Option<Vec<Chain>> {
    let mut found = Vec::new();
    collect(stream, 0, false, &mut found).then_some(found)
}

/// Whether the stream writes a relative module path that no chain reads: `super`, `self::`, or
/// `crate` that is not followed by `::` and a name (`crate::{a, b}`, `crate::*`). A deeper
/// stream counts as yes, so the caller never reads it as free of module paths.
pub(crate) fn names_relative(stream: TokenStream) -> bool {
    relative_in(stream, 0)
}

fn colon(token: Option<&TokenTree>) -> bool {
    matches!(token, Some(TokenTree::Punct(punct)) if punct.as_char() == ':')
}

fn restricted_visibility_group(token: &TokenTree) -> bool {
    let TokenTree::Group(group) = token else {
        return false;
    };
    if group.delimiter() != Delimiter::Parenthesis {
        return false;
    }
    let mut inner = group.stream().into_iter();
    matches!(
        (inner.next(), inner.next()),
        (Some(TokenTree::Ident(scope)), None)
            if scope == "crate" || scope == "super" || scope == "self"
    )
}

fn relative_in(stream: TokenStream, depth: usize) -> bool {
    if depth > MAX_DEPTH {
        return true;
    }
    let mut tokens = stream.into_iter().peekable();
    while let Some(token) = tokens.next() {
        let found = match token {
            TokenTree::Group(group) => relative_in(group.stream(), depth + 1),
            TokenTree::Ident(ident) => {
                let text = ident.to_string();
                // Visibility modifiers `pub(crate)`, `pub(super)`, `pub(self)` scope an item
                // without naming a module path or adding an edge.
                if text == "pub"
                    && depth < MAX_DEPTH
                    && tokens.peek().is_some_and(restricted_visibility_group)
                {
                    tokens.next();
                    false
                } else {
                    let mut ahead = tokens.clone();
                    let (first, second) = (ahead.next(), ahead.next());
                    let named = matches!(ahead.next(), Some(TokenTree::Ident(_)));
                    let path = colon(first.as_ref()) && colon(second.as_ref());
                    text == "super"
                        || (text == "self" && path)
                        || (text == "crate" && !(path && named))
                }
            }
            _ => false,
        };
        if found {
            return true;
        }
    }
    false
}

/// Whether each `crate` of the stream is `$crate`: the crate that defines the macro, wherever the
/// macro expands (AD-614). A bare `crate` names the crate of the call.
pub(crate) fn only_dollar_crate(stream: TokenStream, depth: usize) -> bool {
    if depth > MAX_DEPTH {
        return false;
    }
    let mut dollar = false;
    for token in stream {
        let ok = match &token {
            TokenTree::Group(group) => only_dollar_crate(group.stream(), depth + 1),
            TokenTree::Ident(word) => word != "crate" || dollar,
            _ => true,
        };
        if !ok {
            return false;
        }
        dollar = matches!(&token, TokenTree::Punct(punct) if punct.as_char() == '$');
    }
    true
}

/// The rest of a token stream after one token.
type Rest = std::iter::Peekable<proc_macro2::token_stream::IntoIter>;

/// A definition can generate members and call methods and macros in the same group.
pub(crate) fn definition_names(
    stream: TokenStream,
    depth: usize,
    calls: &mut BTreeSet<String>,
    methods: &mut BTreeSet<String>,
    members: &mut BTreeSet<String>,
) {
    if depth > MAX_DEPTH {
        return;
    }
    let mut tokens = stream.into_iter().peekable();
    while let Some(token) = tokens.next() {
        match &token {
            TokenTree::Group(group) => {
                definition_names(group.stream(), depth + 1, calls, methods, members)
            }
            TokenTree::Ident(word) => {
                let mut ahead = tokens.clone();
                let next = ahead.next();
                if called(next.as_ref(), ahead.next().as_ref()) {
                    calls.insert(plain(word));
                }
                if word != "fn" && word != "const" {
                    continue;
                }
                match next {
                    Some(TokenTree::Ident(name)) => {
                        members.insert(plain(&name));
                    }
                    Some(TokenTree::Punct(dollar)) if dollar.as_char() == '$' => {
                        members.insert(NAME_FROM_CALL.to_owned());
                    }
                    _ => {}
                }
            }
            _ => {
                if let Some(name) = method_ident(&token, &tokens) {
                    methods.insert(plain(&name));
                }
            }
        }
    }
}

/// Whether the stream may write an import or a module: a `use`, `extern` or `mod` word in any
/// group, or a group
/// deeper than the scan reads (AD-608). Tokens without one cannot make a name a re-export.
pub(crate) fn writes_use(stream: TokenStream, depth: usize) -> bool {
    holds_word(stream, depth, &["use", "extern", "mod"])
}

/// Whether the stream holds one of `words` in any group, or nests deeper than the scan reads.
pub(crate) fn holds_word(stream: TokenStream, depth: usize, words: &[&str]) -> bool {
    depth > MAX_DEPTH
        || stream.into_iter().any(|token| match token {
            TokenTree::Group(group) => holds_word(group.stream(), depth + 1, words),
            TokenTree::Ident(word) => words.iter().any(|w| word == w),
            _ => false,
        })
}

/// A `!` and a group after a name: a macro call.
pub(crate) fn called(bang: Option<&TokenTree>, group: Option<&TokenTree>) -> bool {
    bang.is_some_and(|t| is_punct(t, '!')) && matches!(group, Some(TokenTree::Group(_)))
}

pub(crate) fn is_punct(token: &TokenTree, ch: char) -> bool {
    matches!(token, TokenTree::Punct(punct) if punct.as_char() == ch)
}

/// The member name of a `fn $name` of a macro body: a metavariable, so the call gives the name
/// (#1196). A `macro_rules!` body makes no new identifier, so the name is one of the call tokens.
pub(crate) const NAME_FROM_CALL: &str = "$";

fn method_ident(token: &TokenTree, rest: &Rest) -> Option<proc_macro2::Ident> {
    if !matches!(token, TokenTree::Punct(dot) if dot.as_char() == '.') {
        return None;
    }
    let mut ahead = rest.clone();
    let Some(TokenTree::Ident(name)) = ahead.next() else {
        return None;
    };
    let called = match ahead.next() {
        Some(TokenTree::Group(group)) => group.delimiter() == proc_macro2::Delimiter::Parenthesis,
        Some(TokenTree::Punct(colon)) => colon.as_char() == ':',
        _ => false,
    };
    called.then_some(name)
}

/// The chains of an attribute. A lint list (`allow(...)`, `expect(...)`) holds lint names, not
/// paths of the file, so the chains skip its group.
pub(crate) fn attribute_chains(stream: TokenStream) -> Option<Vec<Chain>> {
    let mut found = Vec::new();
    collect(stream, 0, true, &mut found).then_some(found)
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
            TokenTree::Group(group) => {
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
                if names.len() > 1 {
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

fn skips_group(name: &proc_macro2::Ident, next: Option<&TokenTree>) -> bool {
    LINTS.contains(&plain(name).as_str()) && matches!(next, Some(TokenTree::Group(_)))
}

/// Take `::` and the identifier after it, or take nothing.
fn separator_then_name(tokens: &mut Rest) -> Option<String> {
    let mut ahead = tokens.clone();
    let TokenTree::Punct(first) = ahead.next()? else {
        return None;
    };
    if first.as_char() != ':' || first.spacing() != Spacing::Joint || !colon(ahead.next().as_ref())
    {
        return None;
    }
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
        for mut chain in chains(value.parse::<TokenStream>().ok()?)? {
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

/// Helper strings become type syntax only after this bounded token check.
pub(crate) fn bounded_value(text: &str) -> bool {
    !crate::nesting::too_deep(text)
        && text
            .parse::<TokenStream>()
            .ok()
            .is_some_and(|stream| value_depth(stream, 0))
}

fn value_depth(stream: TokenStream, depth: usize) -> bool {
    if depth > 64 {
        return false;
    }
    let mut angles = 0_usize;
    for token in stream {
        match token {
            TokenTree::Punct(p) if p.as_char() == '<' => angles += 1,
            TokenTree::Punct(p) if p.as_char() == '>' => angles = angles.saturating_sub(1),
            TokenTree::Group(group) if !value_depth(group.stream(), depth + angles + 1) => {
                return false
            }
            _ => (),
        }
        if depth + angles > 64 {
            return false;
        }
    }
    true
}

/// Split a stream at its top-level commas: `cfg_attr(a, b, c)` gives three parts.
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
