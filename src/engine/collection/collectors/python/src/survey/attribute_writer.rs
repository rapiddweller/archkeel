// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Attribute writer syntax is independent of import resolution and class identity.

use ruff_python_ast::{Expr, Stmt};

pub(super) const WRITERS: [&str; 4] = ["setattr", "delattr", "__setattr__", "__delattr__"];

pub(super) fn writer(expr: &Expr) -> bool {
    match expr {
        Expr::Name(name) => WRITERS[..2].contains(&name.id.as_str()),
        Expr::Attribute(node) => WRITERS.contains(&node.attr.as_str()),
        _ => false,
    }
}

pub(super) fn bare_annotation(stmt: &Stmt) -> Option<(&Expr, &Expr)> {
    let node = stmt.as_ann_assign_stmt()?;
    let attr = node.target.as_attribute_expr()?;
    let children = (attr.value.as_ref(), node.annotation.as_ref());
    node.value.is_none().then_some(children)
}
