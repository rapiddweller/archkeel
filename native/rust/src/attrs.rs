// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! What a conditional attribute on a `mod` or a `use` item can hide from the scan.
//!
//! A `cfg` can remove a module, a `cfg_attr` can add a `path`, and an attribute macro can rewrite
//! the module. The scan cannot prove an edge across such an item, so it says UNKNOWN.
//! A `cfg(test)` and a `cfg(feature = "x")` of a declared feature are the exceptions, also inside
//! `any` and `all`: the scan reads the item as if the condition were true, so its edges
//! are the union over all features.

use std::collections::BTreeSet;
use std::ops::Range;

use proc_macro2::Span;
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
    let path = attr.path();
    let name = path.get_ident().map(ToString::to_string);
    match (name.as_deref(), &attr.meta) {
        (Some("cfg"), Meta::List(list)) => {
            let condition = list.tokens.to_string();
            (!cfg_is_read(&condition, features))
                .then(|| format!("A cfg condition gates a {what}: cfg({condition})"))
        }
        (Some("cfg_attr"), Meta::List(list)) => split_commas(list.tokens.clone())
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

/// `test`, `feature = "x"` of a declared feature, and `any` and `all` of such conditions. `not` stays UNKNOWN.
/// The scan reads the item as if the condition were true, so a combinator adds no risk when each
/// leaf is one that the scan knows.
fn cfg_is_read(condition: &str, features: &BTreeSet<String>) -> bool {
    let compact: String = condition.split_whitespace().collect();
    known(&compact, features, 0)
}

/// The deepest `any(all(...))` that is read; a deeper condition is UNKNOWN.
const MAX_CFG_DEPTH: usize = 16;

type Position = (usize, usize);

/// A written region whose leading cfg can remove it before macro expansion.
#[derive(Debug)]
pub(crate) struct ConditionalRegion {
    range: Range<Position>,
    condition: Cfg,
}

#[derive(Debug)]
enum Cfg {
    Test,
    Feature(String),
    All(Vec<Self>),
    Any(Vec<Self>),
    Not(Box<Self>),
}

impl Cfg {
    fn parse(meta: Meta, depth: usize) -> Option<Self> {
        if depth == 0 {
            return None;
        }
        match meta {
            Meta::Path(path) if path.is_ident("test") => Some(Self::Test),
            Meta::NameValue(pair) if pair.path.is_ident("feature") => match pair.value {
                Expr::Lit(value) if value.attrs.is_empty() => match value.lit {
                    Lit::Str(feature) => Some(Self::Feature(feature.value())),
                    _ => None,
                },
                _ => None,
            },
            meta @ Meta::List(_) => {
                let mut predicates = kinds::list::<Meta>(&meta)?
                    .into_iter()
                    .map(|item| Self::parse(item, depth - 1))
                    .collect::<Option<Vec<_>>>()?;
                match meta.path() {
                    path if path.is_ident("all") => Some(Self::All(predicates)),
                    path if path.is_ident("any") => Some(Self::Any(predicates)),
                    path if path.is_ident("not") && predicates.len() == 1 => {
                        Some(Self::Not(Box::new(predicates.pop()?)))
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn active(&self, features: &BTreeSet<String>) -> bool {
        match self {
            Self::Test => false,
            Self::Feature(feature) => features.contains(feature),
            Self::All(items) => items.iter().all(|item| item.active(features)),
            Self::Any(items) => items.iter().any(|item| item.active(features)),
            Self::Not(item) => !item.active(features),
        }
    }
}

impl ConditionalRegion {
    pub(crate) fn of(attr: &Attribute, end: Span) -> Option<Self> {
        if !attr.path().is_ident("cfg") {
            return None;
        }
        let condition = Cfg::parse(attr.parse_args().ok()?, MAX_CFG_DEPTH)?;
        let (start, end) = (attr.pound_token.spans[0].start(), end.end());
        let range = (start.line, start.column)..(end.line, end.column);
        Some(Self { range, condition })
    }

    pub(crate) fn inactive(&self, at: Position, features: &BTreeSet<String>) -> bool {
        self.range.contains(&at) && !self.condition.active(features)
    }
}

fn known(condition: &str, features: &BTreeSet<String>, depth: usize) -> bool {
    if depth > MAX_CFG_DEPTH {
        return false;
    }
    if condition == "test" {
        return true;
    }
    if let Some(feature) = condition
        .strip_prefix("feature=\"")
        .and_then(|rest| rest.strip_suffix('"'))
    {
        return features.contains(feature);
    }
    ["any(", "all("].iter().any(|open| {
        condition
            .strip_prefix(open)
            .and_then(|rest| rest.strip_suffix(')'))
            .is_some_and(|inside| {
                let parts = top_level_parts(inside);
                !parts.is_empty() && parts.iter().all(|part| known(part, features, depth + 1))
            })
    })
}

/// Split at the commas that are not inside a bracket or a string.
fn top_level_parts(text: &str) -> Vec<&str> {
    let (mut parts, mut start, mut depth, mut quoted) = (Vec::new(), 0, 0_usize, false);
    for (at, character) in text.char_indices() {
        match character {
            '"' => quoted = !quoted,
            '(' if !quoted => depth += 1,
            ')' if !quoted => depth = depth.saturating_sub(1),
            ',' if !quoted && depth == 0 => {
                parts.push(&text[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    let last = &text[start..];
    if !last.is_empty() {
        parts.push(last);
    }
    parts
}

/// Whether rustc builds the item only in a test build: `#[test]`, a test attribute of a crate
/// (`#[tokio::test]`, `#[rstest]`), `#[cfg(test)]` and `#[cfg(all(test, ..))]`. `any(test, x)`, `not(test)` and `cfg_attr(test, ..)` do not count:
/// production code can still build them, so the scan keeps their edges.
pub(crate) fn is_test_attributes(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| match &attr.meta {
        Meta::List(list) if attr.path().is_ident("cfg") => {
            let compact: String = list.tokens.to_string().split_whitespace().collect();
            needs_test(&compact, 0)
        }
        Meta::NameValue(_) => false,
        _ => test_function(attr.path()),
    })
}

/// `test` and `krate::test` (`tokio::test`, `sqlx::test`), also with arguments, and `rstest`.
fn test_function(path: &syn::Path) -> bool {
    path.segments.last().is_some_and(|last| {
        last.ident == "test" || (path.segments.len() == 1 && last.ident == "rstest")
    })
}

fn needs_test(condition: &str, depth: usize) -> bool {
    if depth > MAX_CFG_DEPTH {
        return false;
    }
    condition == "test"
        || condition
            .strip_prefix("all(")
            .and_then(|rest| rest.strip_suffix(')'))
            .is_some_and(|inside| {
                top_level_parts(inside)
                    .iter()
                    .any(|part| needs_test(part, depth + 1))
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

#[cfg(test)]
#[path = "attrs_tests.rs"]
mod tests;
