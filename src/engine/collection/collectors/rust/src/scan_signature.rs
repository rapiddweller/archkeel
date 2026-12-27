// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Cite the written signature from the spans of the existing syntax walk.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_facts::type_shape::{Binding, Family, TypeShape, Unproven};
use syn::spanned::Spanned;
use syn::{FnArg, GenericArgument, Pat, PathArguments, ReceiverKind, ReturnType, Type};

use crate::definitions::{FieldKind, Signature};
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

/// A later item can hide a prelude name. Use the complete scan while the syntax is still alive.
pub(super) fn finish(
    scan: &mut super::Scan,
    generics: &BTreeSet<String>,
    types: &BTreeMap<(i64, i64), &Type>,
    variants: &BTreeMap<(i64, i64), &syn::Fields>,
) {
    let mut imports = BTreeMap::new();
    let mut globs = BTreeSet::new();
    for r in &scan.references {
        match &r.via {
            super::Via::Use {
                binding: Some(name),
                block: false,
                ..
            } => {
                imports.insert((r.scope.as_slice(), name.as_str()), r);
            }
            super::Via::Glob { block: false, .. } => {
                globs.insert(r.scope.as_slice());
            }
            _ => {}
        }
    }
    let standard = |scope: &[String], path: &syn::Path| {
        let first = crate::tokens::plain(&path.segments.first()?.ident);
        if scan.module_macros
            || scan.gated_file
            || globs.contains(scope)
            || generics.contains(&first)
        {
            return None;
        }
        if path.segments.len() == 1 && scan.names.contains(&first) {
            let import = imports.get(&(scope, first.as_str()))?;
            if scan.counts.get(&first) != Some(&1)
                || scan.conditional_bindings.contains(&first)
                || scan.shadows.contains(&import.root)
                || generics.contains(&import.root)
            {
                return None;
            }
            return Some(import.path.clone());
        }
        if scan.shadows.contains(&first) || path.leading_colon.is_some() && path.segments.len() == 1
        {
            return None;
        }
        Some(
            path.segments
                .iter()
                .map(|s| crate::tokens::plain(&s.ident))
                .collect::<Vec<_>>()
                .join("::"),
        )
    };
    let mut shapes = BTreeMap::new();
    for def in &scan.definitions {
        let standard = |path: &syn::Path| standard(&def.scope, path);
        let at = |site: &Site| {
            let ty = types.get(&(site.line, site.column))?;
            Some(shape(ty, site.excerpt.clone(), &standard, 0))
        };
        let signature = def.signature.iter().flat_map(|sig| {
            sig.parameters
                .iter()
                .filter_map(|(_, _, site)| site.as_ref())
                .chain(&sig.return_type)
        });
        for site in signature.chain(&def.annotation) {
            if let Some(ty) = at(site) {
                shapes.insert((site.line, site.column), ty);
            }
        }
        for field in &def.fields {
            let key = (field.site.line, field.site.column);
            let ty = match &field.kind {
                FieldKind::Struct { ty, .. } => ty.as_ref().and_then(at),
                FieldKind::Variant { payload: text } => variants
                    .get(&key)
                    .and_then(|f| payload(f, text.as_deref(), &standard)),
            };
            if let Some(ty) = ty {
                shapes.insert(key, ty);
            }
        }
    }
    scan.shapes = shapes;
}

fn payload(
    fields: &syn::Fields,
    text: Option<&str>,
    standard: &impl Fn(&syn::Path) -> Option<String>,
) -> Option<TypeShape> {
    if fields.is_empty() {
        return Some(TypeShape::Nothing {});
    }
    let named = matches!(fields, syn::Fields::Named(_));
    let mut args = Vec::new();
    for field in fields {
        let inner = shape(&field.ty, field.ty.span().source_text()?, standard, 0);
        args.push(if named {
            TypeShape::Annotated {
                text: crate::tokens::plain(field.ident.as_ref()?),
                inner: Box::new(inner),
            }
        } else {
            inner
        });
    }
    Some(TypeShape::Collection {
        family: Family::Tuple,
        text: text?.into(),
        open_end: false,
        name: if named { "record" } else { "tuple" }.into(),
        args,
    })
}

fn unknown(text: String, cause: Unproven) -> TypeShape {
    TypeShape::Named {
        text,
        binding: Binding::Unproven { cause },
    }
}

fn shape(
    ty: &Type,
    text: String,
    standard: &impl Fn(&syn::Path) -> Option<String>,
    depth: usize,
) -> TypeShape {
    if depth >= 24 {
        return unknown(text, Unproven::UnsupportedForm);
    }
    let child = |ty: &Type| {
        shape(
            ty,
            ty.span().source_text().unwrap_or_default(),
            standard,
            depth + 1,
        )
    };
    match ty {
        Type::Reference(r) => shape(&r.elem, text, standard, depth + 1),
        Type::Paren(p) => shape(&p.elem, text, standard, depth + 1),
        Type::Slice(s) => collection(text, "slice", vec![child(&s.elem)]),
        Type::Tuple(t) if t.elems.is_empty() => TypeShape::Primitive {
            text,
            name: "unit".into(),
        },
        Type::Tuple(t) => collection(text, "tuple", t.elems.iter().map(child).collect()),
        Type::Path(p) if p.qself.is_none() => {
            let Some(name) = standard(&p.path) else {
                return unknown(text, Unproven::Hidden);
            };
            let Some(args) = arguments(&p.path, child) else {
                return unknown(text, Unproven::UnsupportedForm);
            };
            normalized(&text, &name, args)
                .unwrap_or_else(|_| unknown(text, Unproven::MissingCompilerEvidence))
        }
        _ => unknown(text, Unproven::UnsupportedForm),
    }
}

fn arguments(path: &syn::Path, child: impl Fn(&Type) -> TypeShape) -> Option<Vec<TypeShape>> {
    let mut segments = path.segments.iter().rev();
    let last = segments.next()?;
    if segments.any(|s| !s.arguments.is_none()) {
        return None;
    }
    match &last.arguments {
        PathArguments::None => Some(Vec::new()),
        PathArguments::AngleBracketed(list) => list
            .args
            .iter()
            .map(|arg| match arg {
                GenericArgument::Type(ty) => Some(child(ty)),
                _ => None,
            })
            .collect(),
        _ => None,
    }
}

fn collection(text: String, name: &str, args: Vec<TypeShape>) -> TypeShape {
    let family = match name {
        "map" => Family::Mapping,
        "tuple" => Family::Tuple,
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

/// Keep the arguments of a nonstandard generic for the compiler's definition links.
pub(crate) fn normalized(
    text: &str,
    path: &str,
    args: Vec<TypeShape>,
) -> Result<TypeShape, Vec<TypeShape>> {
    let name = match (path, args.len()) {
        ("bool", 0) => "bool",
        ("u8", 0) => "byte",
        (
            "i8" | "i16" | "i32" | "i64" | "i128" | "isize" | "u16" | "u32" | "u64" | "u128"
            | "usize",
            0,
        ) => "integer",
        ("f32" | "f64", 0) => "number",
        ("String" | "str" | "std::string::String" | "alloc::string::String", 0) => "text",
        ("char", 0) => "char",
        ("Vec" | "std::vec::Vec" | "alloc::vec::Vec", 1) => {
            return Ok(collection(text.into(), "list", args))
        }
        (
            "std::collections::HashMap"
            | "std::collections::BTreeMap"
            | "alloc::collections::BTreeMap"
            | "std::collections::hash::map::HashMap"
            | "alloc::collections::btree::map::BTreeMap",
            2,
        ) => return Ok(collection(text.into(), "map", args)),
        (
            "std::collections::HashSet"
            | "std::collections::BTreeSet"
            | "alloc::collections::BTreeSet"
            | "std::collections::hash::set::HashSet"
            | "alloc::collections::btree::set::BTreeSet",
            1,
        ) => return Ok(collection(text.into(), "set", args)),
        ("Option" | "std::option::Option" | "core::option::Option", 1) => "optional",
        ("Result" | "std::result::Result" | "core::result::Result", 2) => "result",
        _ => return Err(args),
    };
    if args.is_empty() {
        return Ok(TypeShape::Primitive {
            text: text.into(),
            name: name.into(),
        });
    }
    let head = TypeShape::Named {
        text: path.into(),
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
