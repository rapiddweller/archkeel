// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Assignments and expressions evaluated in a class body.

use super::annotation_forms::inert_annotation;
use ruff_python_ast::{Expr, Stmt, StmtFunctionDef};

/// Access to the class or instance namespace can affect any member.
pub(super) fn exposes_receiver(name: &str) -> bool {
    matches!(name, "__class__" | "__dict__")
}

/// A method header can bind class attributes before the method runs (AD-3647).
pub(super) fn inert_header(
    method: &StmtFunctionDef,
    postponed: bool,
    default_allowed: impl Fn(Option<&Expr>) -> bool,
) -> bool {
    method.decorator_list.is_empty()
        && method.type_params.is_none()
        && (postponed || inert_annotation(method.returns.as_deref()))
        && method.parameters.iter().all(|param| {
            default_allowed(param.default()) && (postponed || inert_annotation(param.annotation()))
        })
}

pub(super) fn sequence_elts(expr: &Expr) -> Option<&[Expr]> {
    match expr {
        Expr::Tuple(node) => Some(&node.elts),
        Expr::List(node) => Some(&node.elts),
        _ => None,
    }
}

/// The targets and the value of a plain or annotated assignment; `None` for any other statement.
pub(super) fn assignment_parts(stmt: &Stmt) -> Option<(Vec<&Expr>, Option<&Expr>)> {
    match stmt {
        Stmt::Assign(node) => Some((node.targets.iter().collect(), Some(&node.value))),
        Stmt::AnnAssign(node) => Some((vec![&*node.target], node.value.as_deref())),
        _ => None,
    }
}
