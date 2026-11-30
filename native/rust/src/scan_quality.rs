// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The written sites of Rust quality constructs. Macro input is not expanded syntax.

use archkeel_facts::vocab::RustConstruct;
use proc_macro2::Span;
use syn::{spanned::Spanned, ForeignItem, Item, Meta, Type};

use crate::attrs::kinds::list;
use crate::site::Site;
use crate::tokens::plain;

#[derive(Debug)]
pub(crate) enum Form {
    Written(RustConstruct, Option<String>),
    Cast(Site),
    Value,
    Method,
    Type,
    Expansion,
    Unread,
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
        Item::Mod(item) => item.unsafety,
        _ => None,
    }
    .map(|token| token.span)
}

pub(super) fn foreign_unsafety(item: &ForeignItem) -> Option<Span> {
    match item {
        ForeignItem::Static(item) => match item.safety {
            syn::Safety::Unsafe(token) => Some(token.span),
            _ => None,
        },
        _ => None,
    }
}

pub(super) fn type_form(node: &Type) -> Option<(Form, Span)> {
    match node {
        Type::FnPtr(pointer) => pointer
            .unsafety
            .map(|token| (Form::Written(RustConstruct::Unsafe, None), token.span)),
        Type::Path(path) => {
            let segment = path.path.segments.last()?;
            let syn::PathArguments::AngleBracketed(args) = &segment.arguments else {
                return None;
            };
            args.args
                .iter()
                .any(|arg| matches!(arg, syn::GenericArgument::Type(Type::TraitObject(_))))
                .then(|| (Form::Type, path.span()))
        }
        _ => None,
    }
}

pub(super) fn attribute(meta: &Meta, depth: usize, record: &mut impl FnMut(Form, Span)) {
    if depth == 16 {
        record(Form::Unread, meta.span());
        return;
    }
    let Some(name) = meta.path().get_ident() else {
        return;
    };
    // An imported `r#unsafe` attribute can be a macro, not the keyword wrapper.
    if name == "unsafe" {
        record(Form::Written(RustConstruct::Unsafe, None), name.span());
        return;
    }
    let kind = match plain(name).as_str() {
        "allow" => RustConstruct::Allow,
        "expect" => RustConstruct::Expect,
        "derive" => {
            record(Form::Expansion, meta.span());
            return;
        }
        "cfg_attr" => {
            if let Some(items) = list::<Meta>(meta) {
                for nested in items.iter().skip(1) {
                    attribute(nested, depth + 1, record);
                }
            } else {
                record(Form::Unread, meta.span());
            }
            return;
        }
        _ => return,
    };
    let Some(items) = list::<Meta>(meta) else {
        record(Form::Unread, meta.span());
        return;
    };
    for item in items {
        match item {
            Meta::Path(path) => {
                let lint = path.segments.iter().map(|part| plain(&part.ident));
                let lint = lint.collect::<Vec<_>>().join("::");
                record(Form::Written(kind, Some(lint)), path.span());
            }
            Meta::NameValue(pair)
                if pair
                    .path
                    .get_ident()
                    .is_some_and(|key| plain(key) == "reason") => {}
            _ => record(Form::Unread, item.span()),
        }
    }
}
