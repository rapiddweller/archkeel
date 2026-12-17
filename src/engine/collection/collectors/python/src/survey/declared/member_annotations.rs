// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Python annotation shapes and syntax, independent of the module index.

use ruff_python_ast::Expr;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::survey::declared) enum TypeRef {
    Named(String),
    Builtin(&'static str),
    External(String),
    Mapping {
        owner: String,
        value: Option<Box<TypeRef>>,
    },
    Container {
        kind: &'static str,
        elem: Option<Box<TypeRef>>,
    },
    ExternalResult(String),
}

pub(super) const MAPPING_OWNERS: [&str; 5] = [
    "Mapping",
    "collections.abc",
    "_collections_abc",
    "abc",
    "ABCMeta",
];

pub(super) fn external_type(name: String) -> Option<TypeRef> {
    (!matches!(name.as_str(), "typing.Any" | "typing_extensions.Any"))
        .then_some(TypeRef::External(name))
}

pub(super) fn type_path(name: &str) -> (&str, Option<&str>) {
    name.split_once('.')
        .map_or((name, None), |(head, tail)| (head, Some(tail)))
}

pub(in crate::survey::declared) fn qualified_name(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Name(name) => Some(name.id.to_string()),
        Expr::Attribute(attr) => {
            let mut prefix = qualified_name(&attr.value)?;
            prefix.push('.');
            prefix.push_str(attr.attr.as_str());
            Some(prefix)
        }
        _ => None,
    }
}

pub(super) fn container_element_expr<'a>(kind: &'static str, slice: &'a Expr) -> Option<&'a Expr> {
    if kind != "tuple" {
        return Some(slice);
    }
    match slice.as_tuple_expr()?.elts.as_slice() {
        [elem, Expr::EllipsisLiteral(_)] => Some(elem),
        _ => None,
    }
}
