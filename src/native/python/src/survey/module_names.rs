// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The name rules of the scopes of a module: parameters, `nonlocal` rebinds and private spellings.

use std::collections::HashSet;

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Parameters, Stmt};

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

/// A name that Python mangles inside a class: `__box` is `_C__box` there, so two spellings can
/// name one local.
pub(super) fn private(name: &str) -> bool {
    name.starts_with("__") && !name.ends_with("__")
}

pub(super) fn parameter_names(parameters: &Parameters) -> impl Iterator<Item = String> + '_ {
    let plain = (parameters.posonlyargs.iter())
        .chain(&parameters.args)
        .chain(&parameters.kwonlyargs)
        .map(|p| p.parameter.name.to_string());
    let star = (parameters.vararg.iter())
        .chain(&parameters.kwarg)
        .map(|p| p.name.to_string());
    plain.chain(star)
}
