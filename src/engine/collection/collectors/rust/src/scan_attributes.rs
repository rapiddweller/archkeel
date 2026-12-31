// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! What the scan reads in an attribute: a path in its name, its tokens, its strings and the value
//! of `key = value`. The walker of `scan.rs` owns the facts; this file only fills them.

use proc_macro2::{Delimiter, Span, TokenStream, TokenTree};

use super::state::{Concern, Walker};
use crate::tokens::{read_value, string_paths, MAX_DEPTH, MESSAGE_KEYS};

const UNREAD_STRING: &str = "A string in an attribute holds a path that the scan cannot read";

pub(super) fn concern(walker: &mut Walker<'_>, reason: String, span: Span) {
    let site = walker.site(span);
    walker.out.concerns.push(Concern { reason, site });
}

/// The paths in the strings of attribute tokens (`with = "crate::codec"`), under any key but the
/// message keys of `tokens`.
pub(super) fn attribute_strings(walker: &mut Walker<'_>, tokens: TokenStream, span: Span) {
    let mut found = Vec::new();
    if string_paths(tokens, 0, &mut found).is_none() {
        concern(walker, UNREAD_STRING.to_owned(), span);
    }
    walker.refer_written(found);
}

/// The strings of each attribute that macro tokens write. A string outside an attribute is text:
/// `log!(kind = "crate::codec")` uses no module. `written_paths` reports tokens below `MAX_DEPTH`.
pub(super) fn token_attributes(
    walker: &mut Walker<'_>,
    tokens: TokenStream,
    depth: usize,
    span: Span,
) {
    if depth > MAX_DEPTH {
        return;
    }
    let mut marked = false;
    for token in tokens {
        match token {
            TokenTree::Group(group) if marked && group.delimiter() == Delimiter::Bracket => {
                marked = false;
                attribute_strings(walker, group.stream(), span);
            }
            TokenTree::Group(group) => {
                marked = false;
                token_attributes(walker, group.stream(), depth + 1, span);
            }
            TokenTree::Punct(punct) => {
                marked = punct.as_char() == '#' || (marked && punct.as_char() == '!');
            }
            _ => marked = false,
        }
    }
}

/// The path in the string of `key = "path"`.
pub(super) fn attribute_value(walker: &mut Walker<'_>, key: &str, text: &syn::LitStr) {
    if MESSAGE_KEYS.contains(&key) {
        return;
    }
    let mut found = Vec::new();
    if read_value(&text.value(), text.span(), &mut found).is_none() {
        concern(walker, UNREAD_STRING.to_owned(), text.span());
    }
    walker.refer_written(found);
}

pub(super) fn gate(walker: &mut Walker<'_>, attrs: &[syn::Attribute], what: &str, span: Span) {
    if let Some(reason) = crate::attrs::hidden_by(attrs, what) {
        concern(walker, reason, span);
    }
}
