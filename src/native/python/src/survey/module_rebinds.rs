// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The names that nested functions rebind, for the fresh constructions of a function (AD-3647).

use std::collections::HashSet;

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::Stmt;

/// The names that a `nonlocal` statement of the body or of a nested function names.
pub(super) fn nonlocal_names(body: &[Stmt]) -> HashSet<String> {
    let mut names = HashSet::new();
    body.iter()
        .for_each(|stmt| Rebinds(&mut names).visit_stmt(stmt));
    names
}

struct Rebinds<'s>(&'s mut HashSet<String>);

impl<'a> Visitor<'a> for Rebinds<'_> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        if let Stmt::Nonlocal(node) = stmt {
            self.0.extend(node.names.iter().map(ToString::to_string));
        }
        visitor::walk_stmt(self, stmt);
    }
}
