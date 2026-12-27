// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! What the scan reads in an attribute: a path in its name, its tokens, its strings and the value
//! of `key = value`. The walker of `scan.rs` owns the facts; this file only fills them.

use std::collections::BTreeSet;

use proc_macro2::{Span, TokenStream};

use super::state::{Concern, Walker};
use crate::tokens::{first_name, plain, read_value, string_paths, words, MESSAGE_KEYS};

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

impl Walker<'_> {
    /// The names by which the attribute can call a macro.
    pub(super) fn applied(&mut self, attr: &syn::Attribute) {
        let path = attr.path();
        let mut names: BTreeSet<_> = (path.segments.last().map(|last| plain(&last.ident)))
            .into_iter()
            .collect();
        if let (syn::Meta::List(list), true) = (
            &attr.meta,
            path.is_ident("derive") || path.is_ident("cfg_attr"),
        ) {
            words(list.tokens.clone(), 0, &mut names);
        }
        let site = self.site(attr.pound_token.span);
        self.out
            .applied
            .extend(names.into_iter().map(|name| (name, site.clone())));
    }

    /// `#[proc_macro_derive(Name)]` declares `Name`. The other two forms declare the function name.
    pub(super) fn procedural_macro(&mut self, item: &syn::Item) {
        let syn::Item::Fn(function) = item else {
            return;
        };
        for attr in &function.attrs {
            let path = attr.path();
            let name = if path.is_ident("proc_macro") || path.is_ident("proc_macro_attribute") {
                Some(plain(&function.sig.ident))
            } else if let (true, syn::Meta::List(list)) =
                (path.is_ident("proc_macro_derive"), &attr.meta)
            {
                first_name(&list.tokens.clone().into_iter().collect::<Vec<_>>())
            } else {
                None
            };
            self.out.procedural_macros.extend(name);
        }
    }
}
