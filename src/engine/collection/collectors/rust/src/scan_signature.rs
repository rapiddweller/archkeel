// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Cite the written signature from the spans of the existing syntax walk.

use std::collections::BTreeSet;

use archkeel_facts::type_shape::{Binding, Family, TypeShape, Unproven};
use syn::spanned::Spanned;
use syn::{FnArg, GenericArgument, Pat, PathArguments, ReceiverKind, ReturnType, Type};

use crate::definitions::{Annotation, Signature};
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
            let annotation = annotation(ty)?;
            let ty = &annotation.site;
            let return_start = offset(&site.excerpt, anchor, (ty.line, ty.column))?;
            if site.excerpt.get(start..return_start)?.trim() != "->"
                || !signature_tail(site.excerpt.get(return_start + ty.excerpt.len()..)?)
            {
                return None;
            }
            Some(annotation)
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

fn annotation(ty: &Type) -> Option<Annotation> {
    let site = Site::exact(ty.span())?;
    if !type_tokens(&site.excerpt) {
        return None;
    }
    Some(Annotation {
        shape: shape(ty, site.excerpt.clone(), 0),
        site,
    })
}

fn parameter(arg: &FnArg) -> Option<(String, Site, Option<Annotation>)> {
    let position = Site::exact(arg.span())?;
    match arg {
        FnArg::Typed(arg) if arg.attrs.is_empty() => {
            let Pat::Ident(pattern) = &*arg.pat else {
                return None;
            };
            let name = pattern.ident.to_string();
            let prefix = arg.pat.span().source_text()?;
            parameter_name(&prefix, &name).then_some((name, position, Some(annotation(&arg.ty)?)))
        }
        FnArg::Receiver(arg) if arg.attrs.is_empty() => {
            let ty = match &arg.kind {
                ReceiverKind::Typed(_, ty) => Some(annotation(ty)?),
                ReceiverKind::Value | ReceiverKind::Reference(..) => None,
                _ => return None,
            };
            Some(("self".to_owned(), position, ty))
        }
        _ => None,
    }
}

pub(super) fn field(ty: &Type) -> Option<TypeShape> {
    Some(shape(ty, Site::exact(ty.span())?.excerpt, 0))
}

pub(crate) fn unknown(text: String, cause: Unproven) -> TypeShape {
    TypeShape::Named {
        text,
        binding: Binding::Unproven { cause },
    }
}

pub(super) fn shape(ty: &Type, text: String, depth: usize) -> TypeShape {
    if depth >= 24 {
        return unknown(text, Unproven::UnsupportedForm);
    }
    let child = |ty: &Type| shape(ty, ty.span().source_text().unwrap_or_default(), depth + 1);
    match ty {
        Type::Reference(syn::TypeReference { elem, .. })
        | Type::Paren(syn::TypeParen { elem, .. }) => TypeShape::Annotated {
            text,
            inner: Box::new(child(elem)),
        },
        Type::Slice(s) => collection(text, "slice", vec![child(&s.elem)]),
        Type::Tuple(t) if t.elems.is_empty() => TypeShape::Primitive {
            text,
            name: "unit".into(),
        },
        Type::Tuple(t) => collection(text, "tuple", t.elems.iter().map(child).collect()),
        Type::Path(p) if p.qself.is_none() => {
            let Some(last) = p.path.segments.last() else {
                return unknown(text, Unproven::UnsupportedForm);
            };
            let PathArguments::AngleBracketed(list) = &last.arguments else {
                return unknown(text, Unproven::MissingCompilerEvidence);
            };
            if list.colon2_token.is_some() {
                return unknown(text, Unproven::UnsupportedForm);
            }
            let mut args = Vec::new();
            for arg in &list.args {
                match arg {
                    GenericArgument::Type(ty) => args.push(child(ty)),
                    _ => return unknown(text, Unproven::UnsupportedForm),
                }
            }
            let path = p.path.segments.iter().map(|s| s.ident.to_string());
            let head = path.collect::<Vec<_>>().join("::");
            TypeShape::Applied {
                text,
                head: Box::new(unknown(head, Unproven::MissingCompilerEvidence)),
                args,
            }
        }
        _ => unknown(text, Unproven::UnsupportedForm),
    }
}

pub(super) fn collection(text: String, name: &str, args: Vec<TypeShape>) -> TypeShape {
    let family = match name {
        "map" => Family::Mapping,
        "tuple" | "record" => Family::Tuple,
        _ => Family::Sequence,
    };
    TypeShape::Collection {
        text,
        family,
        name: name.into(),
        args,
        open_end: false,
    }
}

/// A glob has no inventory of imported names. An explicit compiler receipt takes precedence.
pub(crate) fn written(ty: &mut TypeShape, scan: &super::Scan) {
    let children = |args: &mut [_]| args.iter_mut().for_each(|a| written(a, scan));
    let (text, name, args) = match ty {
        TypeShape::Annotated { inner, .. } => return written(inner, scan),
        TypeShape::Collection { args, .. } => return children(args),
        TypeShape::Named { text, .. } => (text.as_str(), text.as_str(), &mut Vec::new()),
        TypeShape::Applied { text, head, args } => {
            children(args);
            (text.as_str(), head.text(), args)
        }
        _ => return,
    };
    let (root, builtin) = match name.strip_prefix("std::collections::") {
        Some(n @ ("HashMap" | "BTreeMap" | "HashSet" | "BTreeSet")) => ("std", n),
        None if args.is_empty() && name != "tuple" => (name, name),
        None if matches!(name, "Vec" | "Option" | "Result") => (name, name),
        _ => return,
    };
    if scan.glob || scan.names.contains(root) || scan.generics.contains(root) {
        return;
    }
    match normalized(text, builtin, std::mem::take(args)) {
        Ok(shape) => *ty = shape,
        Err(original) => *args = original,
    }
}

pub(crate) fn normalized(
    text: &str,
    builtin: &str,
    args: Vec<TypeShape>,
) -> Result<TypeShape, Vec<TypeShape>> {
    let name = match (builtin, args.len()) {
        ("tuple", 0) => "unit",
        ("tuple", _) => return Ok(collection(text.into(), "tuple", args)),
        ("slice", 1) => return Ok(collection(text.into(), "slice", args)),
        ("bool", 0) => "bool",
        ("u8", 0) => "byte",
        (
            "i8" | "i16" | "i32" | "i64" | "i128" | "isize" | "u16" | "u32" | "u64" | "u128"
            | "usize",
            0,
        ) => "integer",
        ("f32" | "f64", 0) => "number",
        ("String" | "str", 0) => "text",
        ("char", 0) => "char",
        ("Vec", 1) => return Ok(collection(text.into(), "list", args)),
        ("HashMap" | "BTreeMap", 2) => return Ok(collection(text.into(), "map", args)),
        ("HashSet" | "BTreeSet", 1) => return Ok(collection(text.into(), "set", args)),
        ("Option", 1) => "optional",
        ("Result", 2) => "result",
        _ => return Err(args),
    };
    if args.is_empty() {
        return Ok(TypeShape::Primitive {
            text: text.into(),
            name: name.into(),
        });
    }
    let head = TypeShape::Named {
        text: builtin.into(),
        binding: Binding::Builtin {
            target: name.into(),
        },
    };
    Ok(TypeShape::Applied {
        text: text.into(),
        head: Box::new(head),
        args,
    })
}
