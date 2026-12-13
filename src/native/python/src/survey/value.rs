// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The parts of an assignment statement.

use ruff_python_ast::{Expr, Stmt};

/// The targets and the value of a plain or annotated assignment; `None` for any other statement.
pub(super) fn assignment_parts(stmt: &Stmt) -> Option<(Vec<&Expr>, Option<&Expr>)> {
    match stmt {
        Stmt::Assign(node) => Some((node.targets.iter().collect(), Some(&node.value))),
        Stmt::AnnAssign(node) => Some((vec![&*node.target], node.value.as_deref())),
        _ => None,
    }
}
