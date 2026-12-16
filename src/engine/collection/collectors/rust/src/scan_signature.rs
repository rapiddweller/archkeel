// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Cite the written signature from the spans of the existing syntax walk.

use std::collections::BTreeSet;

use syn::spanned::Spanned;
use syn::{FnArg, Pat, ReceiverKind, ReturnType};

use crate::definitions::Signature;
use crate::site::{
    coordinates, offset, parameter_list_follows, parameter_name, signature_tail, signature_text,
    type_tokens, Site, MAX_SIGNATURE_BYTES,
};

pub(super) fn read(
    syntax: &syn::Signature,
    attrs: &[syn::Attribute],
    gates: &super::gates::Gates,
) -> Option<Signature> {
    if gates.gated() || !super::gates::signature_inert(attrs) || syntax.variadic.is_some() {
        return None;
    }
    let span = syntax.span();
    if span.byte_range().len() > MAX_SIGNATURE_BYTES {
        return None;
    }
    let site = Site::exact(span)?;
    let parens = syntax.paren_token.span;
    let anchor = (site.line, site.column);
    let after_name = offset(
        &site.excerpt,
        anchor,
        coordinates(syntax.ident.span().end())?,
    )?;
    let before_list = offset(&site.excerpt, anchor, coordinates(parens.open().start())?)?;
    if !parameter_list_follows(site.excerpt.get(after_name..before_list)?) {
        return None;
    }
    let list_text = parens.join().source_text()?;
    let list_text = list_text.strip_prefix('(')?.strip_suffix(')')?;
    if !signature_text(&site.excerpt, list_text) {
        return None;
    }
    let list = Site::at(
        parens.open().end(),
        parens.close().start(),
        list_text.to_owned(),
    )?;
    let after_list = coordinates(parens.close().end())?;
    let start = offset(&site.excerpt, anchor, after_list)?;
    let return_type = match &syntax.output {
        ReturnType::Default if signature_tail(site.excerpt.get(start..)?) => None,
        ReturnType::Default => return None,
        ReturnType::Type(_, ty) => {
            let ty = Site::exact(ty.span())?;
            let return_start = offset(&site.excerpt, anchor, (ty.line, ty.column))?;
            if site.excerpt.get(start..return_start)?.trim() != "->"
                || !type_tokens(&ty.excerpt)
                || !signature_tail(site.excerpt.get(return_start + ty.excerpt.len()..)?)
            {
                return None;
            }
            Some(ty)
        }
    };
    let parameters = syntax
        .inputs
        .iter()
        .map(parameter)
        .collect::<Option<Vec<_>>>()?;
    let mut names = BTreeSet::new();
    if !parameters.iter().all(|(name, _, _)| names.insert(name)) {
        return None;
    }
    Some(Signature {
        site,
        list,
        parameters,
        return_type,
    })
}

fn parameter(arg: &FnArg) -> Option<(String, Site, Option<Site>)> {
    let position = Site::exact(arg.span())?;
    match arg {
        FnArg::Typed(arg) if arg.attrs.is_empty() => {
            let Pat::Ident(pattern) = &*arg.pat else {
                return None;
            };
            let name = pattern.ident.to_string();
            let prefix = arg.pat.span().source_text()?;
            let ty = Site::exact(arg.ty.span())?;
            (parameter_name(&prefix, &name) && type_tokens(&ty.excerpt)).then_some((
                name,
                position,
                Some(ty),
            ))
        }
        FnArg::Receiver(arg) if arg.attrs.is_empty() => {
            let ty = match &arg.kind {
                ReceiverKind::Typed(_, ty) => {
                    let ty = Site::exact(ty.span())?;
                    Some(ty).filter(|site| type_tokens(&site.excerpt))
                }
                ReceiverKind::Value | ReceiverKind::Reference(..) => None,
                _ => return None,
            };
            if matches!(arg.kind, ReceiverKind::Typed(..)) && ty.is_none() {
                return None;
            }
            Some(("self".to_owned(), position, ty))
        }
        _ => None,
    }
}
