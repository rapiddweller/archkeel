// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The shapes of expressions that the annotation rules read: names and assignments.

use ruff_python_ast::{Expr, Identifier, TypeParam};

use super::module_scopes::{imports, Scope};

pub(super) const MAX_FORWARD_DEPTH: usize = 8;

pub(super) fn inert_annotation(annotation: Option<&Expr>) -> bool {
    annotation.is_none_or(|expr| {
        matches!(
            expr,
            Expr::Name(_) | Expr::StringLiteral(_) | Expr::NoneLiteral(_)
        )
    })
}

pub(super) fn alias_marker(expr: &Expr, matches: impl Fn(&Expr) -> bool) -> bool {
    let mut parsed;
    let mut marker = expr;
    for _ in 0..MAX_FORWARD_DEPTH {
        let Expr::StringLiteral(text) = marker else {
            break;
        };
        let Ok(inner) = crate::parse::expression(text.value.to_str()) else {
            return false;
        };
        parsed = inner;
        marker = &parsed;
    }
    matches(marker)
}

pub(super) fn type_alias(expr: &Expr, scopes: &[Scope]) -> bool {
    alias_marker(expr, |marker| typing(marker, scopes, "TypeAlias"))
}

pub(super) enum Arguments<'a> {
    Literal,
    Annotated(&'a Expr, &'a [Expr]),
    Types,
}

pub(super) fn typing(value: &Expr, scopes: &[Scope], member: &str) -> bool {
    ["typing", "typing_extensions"]
        .iter()
        .any(|module| match value {
            Expr::Name(name) => imports(scopes, &name.id, &format!("{module}.{member}")),
            Expr::Attribute(attr) if attr.attr.as_str() == member => {
                matches!(&*attr.value, Expr::Name(base) if imports(scopes, &base.id, module))
            }
            _ => false,
        })
}

pub(super) fn arguments<'a>(
    node: &'a ruff_python_ast::ExprSubscript,
    scopes: &[Scope],
) -> Arguments<'a> {
    if typing(&node.value, scopes, "Literal") {
        return Arguments::Literal;
    }
    if typing(&node.value, scopes, "Annotated") {
        return annotated(&node.slice);
    }
    Arguments::Types
}

pub(super) fn annotated(slice: &Expr) -> Arguments<'_> {
    if let Expr::Tuple(items) = slice {
        if let [first, rest @ ..] = &items.elts[..] {
            // An unpacking can supply zero items. The next item can then be the type.
            if !rest.is_empty() && !matches!(first, Expr::Starred(_)) {
                return Arguments::Annotated(first, rest);
            }
        }
    }
    Arguments::Types
}

pub(super) fn last(expr: &Expr) -> Option<&str> {
    match expr {
        Expr::Name(node) => Some(node.id.as_str()),
        Expr::Attribute(node) => Some(Identifier::as_str(&node.attr)),
        _ => None,
    }
}

pub(super) fn parameter_types(param: &TypeParam) -> impl Iterator<Item = &Expr> {
    let bound = match param {
        TypeParam::TypeVar(var) => var.bound.as_deref(),
        TypeParam::TypeVarTuple(_) | TypeParam::ParamSpec(_) => None,
    };
    bound.into_iter().chain(param.default())
}
