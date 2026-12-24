// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! What a conditional attribute on a `mod` or a `use` item can hide from the scan.
//!
//! A `cfg` can remove a module, a `cfg_attr` can add a `path`, and an attribute macro can rewrite
//! the module. The scan cannot prove an edge across such an item, so it says UNKNOWN.
//! A `cfg(test)` and a `cfg(feature = "x")` of a declared feature are the exceptions, also inside
//! `any` and `all`: the scan reads the item as if the condition were true, so its edges
//! are the union over the selected features. Only checked member evidence narrows that union.

use std::collections::BTreeSet;

use syn::{Attribute, Expr, ExprLit, ImplItem, Item, Lit, Meta, TraitItem};

use crate::tokens::{first_name, split_commas};

#[path = "attribute_kinds.rs"]
pub(crate) mod kinds;
#[path = "derive_model.rs"]
pub(crate) mod model;

/// The first reason that an attribute list hides something, or `None`.
pub(crate) fn hidden_by(
    attrs: &[Attribute],
    what: &str,
    features: &BTreeSet<String>,
) -> Option<String> {
    attrs.iter().find_map(|attr| reason(attr, what, features))
}

fn reason(attr: &Attribute, what: &str, features: &BTreeSet<String>) -> Option<String> {
    match &attr.meta {
        Meta::List(list) if list.path.is_ident("cfg") => (!Cfg::Known(features).matches(list))
            .then(|| format!("A cfg condition gates a {what}: cfg({})", list.tokens)),
        Meta::List(list) if list.path.is_ident("cfg_attr") => split_commas(list.tokens.clone())
            .iter()
            .skip(1)
            .any(|part| !first_name(part).is_some_and(|name| lint_like(&name)))
            .then(|| format!("A cfg_attr gates a {what}: cfg_attr({})", list.tokens)),
        _ => None,
    }
}

fn lint_like(name: &str) -> bool {
    matches!(
        name,
        "allow"
            | "warn"
            | "deny"
            | "forbid"
            | "expect"
            | "doc"
            | "must_use"
            | "inline"
            | "deprecated"
    )
}

/// The deepest `any(all(...))` that is read; a deeper condition is UNKNOWN.
const MAX_CFG_DEPTH: usize = 16;

type Conditions = syn::punctuated::Punctuated<Meta, syn::token::Comma>;

enum Cfg<'a> {
    Known(&'a BTreeSet<String>),
    NeedsTest(Option<&'a BTreeSet<String>>),
}

impl Cfg<'_> {
    fn matches(&self, list: &syn::MetaList) -> bool {
        let Ok(parts) = list.parse_args_with(Conditions::parse_terminated) else {
            return false;
        };
        parts.len() == 1 && parts.first().is_some_and(|part| self.condition(part, 0))
    }

    fn condition(&self, meta: &Meta, depth: usize) -> bool {
        if depth > MAX_CFG_DEPTH {
            return false;
        }
        match meta {
            Meta::Path(path) => path.is_ident("test"),
            Meta::NameValue(pair) if pair.path.is_ident("feature") => {
                let Expr::Lit(ExprLit {
                    lit: Lit::Str(name),
                    ..
                }) = &pair.value
                else {
                    return false;
                };
                match self {
                    Self::Known(features) | Self::NeedsTest(Some(features)) => {
                        features.contains(&name.value())
                    }
                    Self::NeedsTest(None) => false,
                }
            }
            Meta::List(list) if list.path.is_ident("all") || list.path.is_ident("any") => {
                self.group(list, depth + 1)
            }
            _ => false,
        }
    }

    fn group(&self, list: &syn::MetaList, depth: usize) -> bool {
        let Ok(parts) = list.parse_args_with(Conditions::parse_terminated) else {
            return false;
        };
        // One required test conjunct suffices. Every alternative must require a test.
        if matches!(self, Self::NeedsTest(_)) && list.path.is_ident("all") {
            parts.iter().any(|part| self.condition(part, depth))
        } else {
            !parts.is_empty() && parts.iter().all(|part| self.condition(part, depth))
        }
    }
}

/// Whether the compiler's written attribute list requires a checked test feature or test cfg.
pub(crate) fn gate_needs_test(text: &str, features: &BTreeSet<String>) -> bool {
    use syn::parse::Parser;

    Conditions::parse_terminated
        .parse_str(text)
        .is_ok_and(|parts| {
            parts.iter().any(|part| {
                matches!(part, Meta::List(list) if list.path.is_ident("cfg")
                && Cfg::NeedsTest(Some(features)).matches(list))
            })
        })
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Scope<'a> {
    pub(crate) code_index: bool,
    exclude_test_functions: bool,
    test_features: Option<&'a BTreeSet<String>>,
}

impl<'a> Scope<'a> {
    pub(crate) fn new(
        production: bool,
        code_index: bool,
        features: Option<&'a BTreeSet<String>>,
    ) -> Self {
        Self {
            code_index,
            exclude_test_functions: production,
            test_features: features.filter(|_| production && !code_index),
        }
    }

    pub(crate) fn excludes(self, attrs: &[Attribute]) -> bool {
        !self.code_index
            && attrs.iter().any(|attr| match &attr.meta {
                Meta::List(list) if list.path.is_ident("cfg") => {
                    Cfg::NeedsTest(self.test_features).matches(list)
                }
                Meta::NameValue(_) => false,
                _ => self.exclude_test_functions && test_function(attr.path()),
            })
    }

    pub(crate) fn excludes_file(self, attrs: &[Attribute]) -> bool {
        Self {
            exclude_test_functions: false,
            ..self
        }
        .excludes(attrs)
    }

    pub(crate) fn without_features(self) -> Self {
        Self {
            test_features: None,
            ..self
        }
    }
}

/// True for the plain test configuration; other conditions still need their own evidence.
pub(crate) fn plain_test_cfg(attr: &Attribute) -> bool {
    attr.path().is_ident("cfg")
        && attr
            .parse_args::<syn::Ident>()
            .is_ok_and(|condition| condition == "test")
}

/// Whether only the test build has the item. A code index reads such an item as code.
pub(crate) fn test_build_only(attrs: &[Attribute]) -> bool {
    test_entry(attrs) || attrs.iter().any(plain_test_cfg)
}

/// A built-in test function attribute makes this function a harness entry point.
pub(crate) fn test_entry(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| attr.path().is_ident("test"))
}

/// `test` and `krate::test` (`tokio::test`, `sqlx::test`), also with arguments, and `rstest`.
fn test_function(path: &syn::Path) -> bool {
    path.segments.last().is_some_and(|last| {
        last.ident == "test" || (path.segments.len() == 1 && last.ident == "rstest")
    })
}

/// The attributes of a member of an `impl` block or a `trait`: their variants have one shape.
macro_rules! member_attributes {
    ($item:expr, $kind:ident) => {
        match $item {
            $kind::Const(item) => &item.attrs,
            $kind::Fn(item) => &item.attrs,
            $kind::Type(item) => &item.attrs,
            $kind::Macro(item) => &item.attrs,
            _ => &[],
        }
    };
}

pub(crate) fn impl_item_attributes(item: &syn::ImplItem) -> &[Attribute] {
    member_attributes!(item, ImplItem)
}

pub(crate) fn trait_item_attributes(item: &syn::TraitItem) -> &[Attribute] {
    member_attributes!(item, TraitItem)
}

pub(crate) fn foreign_attributes(item: &syn::ForeignItem) -> &[Attribute] {
    match item {
        syn::ForeignItem::Fn(item) => &item.attrs,
        syn::ForeignItem::Static(item) => &item.attrs,
        syn::ForeignItem::Type(item) => &item.attrs,
        syn::ForeignItem::Macro(item) => &item.attrs,
        _ => &[],
    }
}

/// `syn` stores a statement expression's outer attributes on its expression variant.
pub(crate) fn expression_attributes(expr: &Expr) -> &[Attribute] {
    match expr {
        Expr::Array(e) => &e.attrs,
        Expr::Assign(e) => &e.attrs,
        Expr::Async(e) => &e.attrs,
        Expr::Await(e) => &e.attrs,
        Expr::Binary(e) => &e.attrs,
        Expr::Block(e) => &e.attrs,
        Expr::Break(e) => &e.attrs,
        Expr::Call(e) => &e.attrs,
        Expr::Cast(e) => &e.attrs,
        Expr::Closure(e) => &e.attrs,
        Expr::Const(e) => &e.attrs,
        Expr::Continue(e) => &e.attrs,
        Expr::Field(e) => &e.attrs,
        Expr::ForLoop(e) => &e.attrs,
        Expr::Group(e) => &e.attrs,
        Expr::If(e) => &e.attrs,
        Expr::Index(e) => &e.attrs,
        Expr::Infer(e) => &e.attrs,
        Expr::Let(e) => &e.attrs,
        Expr::Lit(e) => &e.attrs,
        Expr::Loop(e) => &e.attrs,
        Expr::Macro(e) => &e.attrs,
        Expr::Match(e) => &e.attrs,
        Expr::MethodCall(e) => &e.attrs,
        Expr::Paren(e) => &e.attrs,
        Expr::Path(e) => &e.attrs,
        Expr::Range(e) => &e.attrs,
        Expr::RawAddr(e) => &e.attrs,
        Expr::Reference(e) => &e.attrs,
        Expr::Repeat(e) => &e.attrs,
        Expr::Return(e) => &e.attrs,
        Expr::Struct(e) => &e.attrs,
        Expr::Try(e) => &e.attrs,
        Expr::TryBlock(e) => &e.attrs,
        Expr::Tuple(e) => &e.attrs,
        Expr::Unary(e) => &e.attrs,
        Expr::Unsafe(e) => &e.attrs,
        Expr::While(e) => &e.attrs,
        Expr::Yield(e) => &e.attrs,
        _ => &[],
    }
}

/// The attributes of a statement that is no item: a `let` or a macro call.
pub(crate) fn statement_attributes(stmt: &syn::Stmt) -> &[Attribute] {
    match stmt {
        syn::Stmt::Local(local) => &local.attrs,
        syn::Stmt::Macro(mac) => &mac.attrs,
        _ => &[],
    }
}

/// The attributes of an item, whatever its kind.
pub(crate) fn item_attributes(item: &Item) -> &[Attribute] {
    match item {
        Item::Const(item) => &item.attrs,
        Item::Enum(item) => &item.attrs,
        Item::ExternCrate(item) => &item.attrs,
        Item::Fn(item) => &item.attrs,
        Item::ForeignMod(item) => &item.attrs,
        Item::Impl(item) => &item.attrs,
        Item::Macro(item) => &item.attrs,
        Item::Mod(item) => &item.attrs,
        Item::Static(item) => &item.attrs,
        Item::Struct(item) => &item.attrs,
        Item::Trait(item) => &item.attrs,
        Item::TraitAlias(item) => &item.attrs,
        Item::Type(item) => &item.attrs,
        Item::Union(item) => &item.attrs,
        Item::Use(item) => &item.attrs,
        _ => &[],
    }
}

/// The literal of `#[path = "x.rs"]`; `Err` when the attribute has no string literal.
pub(crate) fn path_literal(attrs: &[Attribute]) -> Result<Option<String>, String> {
    let Some(attr) = attrs.iter().find(|attr| attr.path().is_ident("path")) else {
        return Ok(None);
    };
    let Meta::NameValue(pair) = &attr.meta else {
        return Err("A path attribute has no value".to_owned());
    };
    match &pair.value {
        Expr::Lit(ExprLit {
            lit: Lit::Str(text),
            ..
        }) => Ok(Some(text.value())),
        _ => Err("A path attribute is not a string literal".to_owned()),
    }
}

// All four walks must stop at the same nested cfg boundaries.
macro_rules! scoped_nodes {
    ($($scope:ident).+) => {
        fn visit_expr(&mut self, node: &'ast syn::Expr) {
            if !self.$($scope).+(crate::attrs::expression_attributes(node)) {
                visit::visit_expr(self, node);
            }
        }

        fn visit_arm(&mut self, node: &'ast syn::Arm) {
            if !self.$($scope).+(&node.attrs) {
                visit::visit_arm(self, node);
            }
        }

        fn visit_field(&mut self, node: &'ast syn::Field) {
            if !self.$($scope).+(&node.attrs) {
                visit::visit_field(self, node);
            }
        }

        fn visit_field_value(&mut self, node: &'ast syn::FieldValue) {
            if !self.$($scope).+(&node.attrs) {
                visit::visit_field_value(self, node);
            }
        }

        fn visit_variant(&mut self, node: &'ast syn::Variant) {
            if !self.$($scope).+(&node.attrs) {
                visit::visit_variant(self, node);
            }
        }

        fn visit_fn_arg(&mut self, node: &'ast syn::FnArg) {
            let attrs = match node {
                syn::FnArg::Receiver(arg) => &arg.attrs,
                syn::FnArg::Typed(arg) => &arg.attrs,
            };
            if !self.$($scope).+(attrs) {
                visit::visit_fn_arg(self, node);
            }
        }
    };
}
pub(crate) use scoped_nodes;

#[cfg(test)]
#[path = "../tests/unit/attrs_tests.rs"]
mod tests;
