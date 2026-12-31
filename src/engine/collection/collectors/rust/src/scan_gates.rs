// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Which attributes keep an item as written in every configuration, and which inline modules a
//! `cfg` or another attribute may remove. A `cfg` is not inert. A `cfg_attr` is inert only when it
//! can add lint attributes alone.

use syn::{
    punctuated::Punctuated, Attribute, Expr, GenericArgument, GenericParam, ImplItem, ImplItemFn,
    Item, ItemImpl, Meta, PathArguments, ReceiverKind, Signature, Type,
};

use crate::attrs::kinds;
use crate::definitions::SelfKind;
use crate::tokens::{plain, LINTS};

/// The attributes besides the lints (`LINTS`) that change no item and remove it in no configuration:
/// an `impl` block or a `fn` with only these or a lint is as written. A conditional lint also
/// leaves the item as written. Any other attribute can be a macro that rewrites the item or a
/// `cfg` that removes it.
const INERT_BESIDES_LINTS: [&str; 7] = [
    "doc",
    "deprecated",
    "must_use",
    "inline",
    "cold",
    "track_caller",
    "automatically_derived",
];

/// The extra attributes that a `mod` item may have and stay in every configuration.
const MODULE: [&str; 3] = ["path", "macro_use", "no_std"];

/// The extra attributes of a struct or an enum that keep its type as written. A derive only adds
/// items; a derived inherent member `m` beside a read one would be two members `m` (E0592).
const TYPE: [&str; 3] = ["derive", "repr", "non_exhaustive"];

fn only(attrs: &[Attribute], extra: &[&str], code_index: bool) -> bool {
    attrs.iter().all(|attr| {
        let path = attr.path();
        if code_index && crate::attrs::plain_test_cfg(attr) {
            return true;
        }
        if path.is_ident("cfg_attr") {
            return conditional_lints(attr);
        }
        let tool = path.segments.len() == 2
            && path
                .segments
                .first()
                .is_some_and(|first| ["rustfmt", "clippy"].contains(&plain(&first.ident).as_str()));
        tool || path.get_ident().is_some_and(|name| {
            let name = plain(name);
            INERT_BESIDES_LINTS.contains(&name.as_str())
                || LINTS.contains(&name.as_str())
                || extra.contains(&name.as_str())
        })
    })
}

/// A conditional lint cannot remove or rewrite an item in any configuration.
fn conditional_lints(attr: &Attribute) -> bool {
    let Ok(args) = attr.parse_args_with(Punctuated::<Meta, syn::token::Comma>::parse_terminated)
    else {
        return false;
    };
    args.len() > 1
        && args.iter().skip(1).all(|item| {
            matches!(item, Meta::List(list) if list.path.get_ident().is_some_and(|id| LINTS.contains(&plain(id).as_str())))
        })
}

/// Whether each attribute is inert or a tool attribute such as `rustfmt::skip`.
pub(super) fn inert(attrs: &[Attribute]) -> bool {
    only(attrs, &[], false)
}

/// A linkage attribute changes the linker name, not the written Rust signature.
pub(super) fn signature_inert(attrs: &[Attribute]) -> bool {
    attrs.iter().all(|attr| {
        kinds::inert(attr.path()) || attr.path().is_ident("cfg_attr") && conditional_lints(attr)
    })
}

/// Whether these attributes preserve the module in the selected code scope.
pub(super) fn module_inert(attrs: &[Attribute], code_index: bool) -> bool {
    only(attrs, &MODULE, code_index)
}

pub(super) fn test_call_inert(attrs: &[Attribute], code_index: bool) -> bool {
    only(attrs, if code_index { &["test"] } else { &[] }, code_index)
}

/// The exact `cfg` chain of a file module, or no proof for another module attribute.
pub(super) fn module_cfg(attrs: &[Attribute]) -> Option<Vec<String>> {
    let mut gates = Vec::new();
    for attr in attrs {
        if attr.path().is_ident("cfg") {
            let Meta::List(list) = &attr.meta else {
                return None;
            };
            if list.tokens.is_empty() {
                return None;
            }
            gates.push(list.tokens.to_string());
        } else if attr.path().is_ident("cfg_attr") || !inert(std::slice::from_ref(attr)) {
            return None;
        }
    }
    Some(gates)
}

/// Whether a struct or an enum keeps its type as written in every configuration.
pub(super) fn type_inert(attrs: &[Attribute]) -> bool {
    only(attrs, &TYPE, false)
}

/// The kind of the `self` parameter as written, or `None` for a typed `self: X` or no `self`.
pub(super) fn kind_of(sig: &Signature) -> Option<SelfKind> {
    match &sig.receiver()?.kind {
        ReceiverKind::Value => Some(SelfKind::Value),
        ReceiverKind::Reference(_, _, None) => Some(SelfKind::Shared),
        ReceiverKind::Reference(_, _, Some(_)) => Some(SelfKind::Unique),
        // A typed `self: X`, and any form that a later syn adds (`&pin self`): no kind.
        _ => None,
    }
}

/// What the attributes of one enclosing scope do.
#[derive(Debug)]
struct Gate {
    gated: bool,
    test_build: bool,
}

/// The enclosing scopes that a `cfg` or another attribute may remove.
#[derive(Debug, Default)]
pub(super) struct Gates {
    scopes: Vec<Gate>,
}

impl Gates {
    /// An enclosing scope can disappear or change before compilation.
    pub(super) fn gated(&self) -> bool {
        self.scopes.iter().any(|scope| scope.gated)
    }

    /// Only the test build has an enclosing scope.
    pub(super) fn test_build(&self) -> bool {
        self.scopes.iter().any(|scope| scope.test_build)
    }

    pub(super) fn enter_module(&mut self, attrs: &[Attribute], code_index: bool) {
        self.scopes.push(Gate {
            gated: !module_inert(attrs, code_index),
            test_build: crate::attrs::test_build_only(attrs),
        });
    }

    pub(super) fn enter_item(&mut self, attrs: &[Attribute]) {
        self.scopes.push(Gate {
            gated: !signature_inert(attrs),
            test_build: crate::attrs::test_build_only(attrs),
        });
    }

    pub(super) fn leave(&mut self) {
        self.scopes.pop();
    }
}

/// The path of the type of an `impl` block when the block is exact: a plain relative path with
/// no type or const argument, no type or const parameter on the block, and only inert attributes.
pub(super) fn exact_path(item: &ItemImpl) -> Option<Vec<String>> {
    let generic =
        (item.generics.params.iter()).any(|param| !matches!(param, GenericParam::Lifetime(_)));
    if generic || !inert(&item.attrs) {
        return None;
    }
    plain_path(&item.self_ty)
}

/// The names of a simple path. Then the last name of a path with a holder, as `Type::name` and
/// `<T as Trait>::name`: only this name of the target is sure.
pub(super) fn path_names(node: &syn::ExprPath) -> (Option<Vec<String>>, Option<String>) {
    let segments = &node.path.segments;
    let plain_segments = (segments.iter()).all(|s| matches!(s.arguments, PathArguments::None));
    let simple = node.qself.is_none() && node.path.leading_colon.is_none() && plain_segments;
    let names: Vec<_> = segments.iter().map(|s| plain(&s.ident)).collect();
    let held = node.qself.is_some() || names.len() > 1;
    let last = names.last().filter(|_| held).cloned();
    (simple.then_some(names), last)
}

pub(super) fn method_kind(method: &ImplItemFn) -> Option<SelfKind> {
    if !inert(&method.attrs)
        || !method.sig.generics.params.is_empty()
        || method.sig.generics.where_clause.is_some()
    {
        return None;
    }
    kind_of(&method.sig)
}

pub(super) fn same_receiver<'a>(
    item: &'a ItemImpl,
    name: &str,
    kind: SelfKind,
    arity: usize,
) -> Option<&'a ImplItemFn> {
    let mut candidates = item.items.iter().filter_map(|member| match member {
        ImplItem::Fn(method) if method.sig.ident == name => Some(method),
        _ => None,
    });
    let method = candidates.next()?;
    // A match at the exact receiver step wins before further borrowing or dereferencing.
    (candidates.next().is_none()
        && method_kind(method) == Some(kind)
        && method.sig.inputs.len().saturating_sub(1) == arity)
        .then_some(method)
}

pub(super) fn plain_self(expr: &Expr) -> bool {
    matches!(expr, Expr::Path(path) if path.attrs.is_empty()
        && path.qself.is_none() && path.path.is_ident("self"))
}

/// The segments of a plain relative type path: no qualified self, no leading `::`, and no type
/// or const argument (a lifetime does not change which inherent methods a type has).
fn plain_path(ty: &Type) -> Option<Vec<String>> {
    let Type::Path(path) = ty else {
        return None;
    };
    if path.qself.is_some() || path.path.leading_colon.is_some() {
        return None;
    }
    let mut names = Vec::new();
    for segment in &path.path.segments {
        match &segment.arguments {
            PathArguments::None => {}
            PathArguments::AngleBracketed(list)
                if list
                    .args
                    .iter()
                    .all(|arg| matches!(arg, GenericArgument::Lifetime(_))) => {}
            _ => return None,
        }
        names.push(plain(&segment.ident));
    }
    Some(names)
}

/// The name that an item binds in its module.
pub(super) fn item_name(item: &Item) -> Option<String> {
    let ident = match item {
        Item::Fn(item) => &item.sig.ident,
        Item::Struct(item) => &item.ident,
        Item::Enum(item) => &item.ident,
        Item::Union(item) => &item.ident,
        Item::Trait(item) => &item.ident,
        Item::TraitAlias(item) => &item.ident,
        Item::Type(item) => &item.ident,
        Item::Const(item) => &item.ident,
        Item::Static(item) => &item.ident,
        Item::Mod(item) => &item.ident,
        Item::Macro(item) => item.ident.as_ref()?,
        Item::ExternCrate(item) => item.rename.as_ref().map_or(&item.ident, |(_, name)| name),
        _ => return None,
    };
    Some(plain(ident))
}
