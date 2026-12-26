// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Paths inside a token stream: the body of a macro call or of an attribute.
//!
//! A macro body is not Rust syntax, so `syn` cannot parse it. The scan reads `a::b::c` chains of
//! identifiers and, in an attribute, a string that is only such a path.

use proc_macro2::{Spacing, Span, TokenStream, TokenTree};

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

fn colon(token: Option<&TokenTree>) -> bool {
    matches!(token, Some(TokenTree::Punct(punct)) if punct.as_char() == ':')
}

/// The rest of a token stream after one token.
type Rest = std::iter::Peekable<proc_macro2::token_stream::IntoIter>;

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
