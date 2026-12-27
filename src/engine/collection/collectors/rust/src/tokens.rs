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
    /// A macro substitution gives the next name of the path (`crate::$name`).
    pub open: bool,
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

fn colon(token: Option<&TokenTree>) -> bool {
    matches!(token, Some(TokenTree::Punct(punct)) if punct.as_char() == ':')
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

/// Each identifier in the attributes that the tokens of a macro write.
pub(crate) fn attribute_words(stream: TokenStream, depth: usize, found: &mut BTreeSet<String>) {
    if depth > MAX_DEPTH {
        return;
    }
    let mut hash = false;
    for token in stream {
        let attribute = std::mem::replace(&mut hash, is_punct(&token, '#'));
        match token {
            TokenTree::Group(group) if attribute => words(group.stream(), depth + 1, found),
            TokenTree::Group(group) => attribute_words(group.stream(), depth + 1, found),
            _ => {}
        }
    }
}

pub(crate) fn is_punct(token: &TokenTree, ch: char) -> bool {
    matches!(token, TokenTree::Punct(punct) if punct.as_char() == ch)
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
                let open = goes_on_in_metavariable(&tokens);
                if names.len() > 1 || (open && rooted(&names)) {
                    found.push(Chain {
                        names,
                        span: first.span(),
                        absolute: before >= 2,
                        metavariable,
                        open,
                    });
                }
            }
            _ => {}
        }
    }
    true
}

/// Whether the path starts at a module and not at a name of its scope.
pub(crate) fn rooted(names: &[String]) -> bool {
    (names.first()).is_some_and(|name| ["crate", "self", "super"].contains(&name.as_str()))
}

fn goes_on_in_metavariable(rest: &Rest) -> bool {
    let mut ahead = rest.clone();
    [':', ':', '$']
        .into_iter()
        .all(|ch| ahead.next().is_some_and(|token| is_punct(&token, ch)))
}

pub(crate) enum TokenCallForm {
    /// `a::b(..)`.
    Path,
    /// `x.name(..)` or `x.name::<T>(..)`.
    Method,
    /// `name!(..)`.
    Macro,
}

/// A call that macro tokens write: its names and its form.
pub(crate) struct TokenCall {
    pub names: Vec<String>,
    pub span: Span,
    pub form: TokenCallForm,
}

/// Each written call in `stream`, in any group that the scan follows.
pub(crate) fn written_calls(stream: TokenStream, depth: usize, found: &mut Vec<TokenCall>) {
    if depth > MAX_DEPTH {
        return;
    }
    let mut tokens = stream.into_iter().peekable();
    let mut dots = 0_u8;
    while let Some(token) = tokens.next() {
        let method = std::mem::take(&mut dots);
        match token {
            TokenTree::Group(group) => written_calls(group.stream(), depth + 1, found),
            TokenTree::Punct(punct) if punct.as_char() == '.' => dots = method.saturating_add(1),
            TokenTree::Ident(first) => {
                let mut names = vec![plain(&first)];
                while let Some(name) = separator_then_name(&mut tokens) {
                    names.push(name);
                }
                let form = match (method == 1, called(&tokens)) {
                    (true, Some(Called::Function)) => TokenCallForm::Method,
                    (_, Some(Called::Macro)) if names.len() == 1 => TokenCallForm::Macro,
                    (false, Some(Called::Function)) if names.len() > 1 => TokenCallForm::Path,
                    _ => continue,
                };
                let span = first.span();
                found.push(TokenCall { names, span, form });
            }
            _ => {}
        }
    }
}

enum Called {
    Function,
    Macro,
}

/// What the tokens after a name call: `(..)` or `::<..>(..)` a function, `!` and a group a macro.
fn called(rest: &Rest) -> Option<Called> {
    let mut ahead = rest.clone();
    let mut next = ahead.next()?;
    if is_punct(&next, '!') {
        return matches!(ahead.next()?, TokenTree::Group(_)).then_some(Called::Macro);
    }
    if is_punct(&next, ':') && is_punct(&ahead.next()?, ':') && is_punct(&ahead.next()?, '<') {
        let mut open = 1_usize;
        while open > 0 {
            match ahead.next()? {
                TokenTree::Punct(punct) if punct.as_char() == '<' => open += 1,
                TokenTree::Punct(punct) if punct.as_char() == '>' => open -= 1,
                _ => {}
            }
        }
        next = ahead.next()?;
    }
    matches!(&next, TokenTree::Group(group) if group.delimiter() == Delimiter::Parenthesis)
        .then_some(Called::Function)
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
            open: false,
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
