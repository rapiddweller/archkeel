// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The written sites of Rust quality constructs. Macro input is not expanded syntax.

use archkeel_facts::vocab::RustConstruct;
use proc_macro2::Span;
use syn::{punctuated::Punctuated, spanned::Spanned, token::Comma, Item, Meta};

use crate::site::Site;

#[derive(Debug)]
pub(crate) enum Form {
    Written(RustConstruct, Option<String>),
    Cast(Site),
    Value,
    Method,
    Type,
    Expansion,
}

#[derive(Debug)]
pub(crate) struct Observation {
    pub(crate) form: Form,
    pub(crate) site: Site,
    pub(crate) end_column: i64,
    pub(crate) inline: Vec<String>,
}

pub(super) fn item_unsafety(item: &Item) -> Option<Span> {
    match item {
        Item::Impl(item) => item.unsafety,
        Item::Trait(item) => item.unsafety,
        Item::ForeignMod(item) => item.unsafety,
        _ => None,
    }
    .map(|token| token.span)
}

pub(super) fn attribute(meta: &Meta, depth: usize, record: &mut impl FnMut(Form, Span)) {
    let Meta::List(list) = meta else { return };
    if depth == 16 {
        record(Form::Expansion, meta.span());
        return;
    }
    let path = list.path.get_ident();
    let kind = match path {
        Some(path) if path == "allow" => RustConstruct::Allow,
        Some(path) if path == "expect" => RustConstruct::Expect,
        Some(path) if path == "derive" => {
            record(Form::Expansion, meta.span());
            return;
        }
        Some(path) if path == "cfg_attr" => {
            if let Ok(items) = list.parse_args_with(Punctuated::<Meta, Comma>::parse_terminated) {
                for nested in items.iter().skip(1) {
                    attribute(nested, depth + 1, record);
                }
            } else {
                record(Form::Expansion, meta.span());
            }
            return;
        }
        _ => return,
    };
    if let Ok(items) = list.parse_args_with(Punctuated::<Meta, Comma>::parse_terminated) {
        for item in items {
            if let Meta::Path(path) = item {
                let lint = path
                    .segments
                    .iter()
                    .map(|part| part.ident.to_string())
                    .collect::<Vec<_>>()
                    .join("::");
                record(Form::Written(kind, Some(lint)), path.span());
            }
        }
    } else {
        record(Form::Expansion, meta.span());
    }
}
