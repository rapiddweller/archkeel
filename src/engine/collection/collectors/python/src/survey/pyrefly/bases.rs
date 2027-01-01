// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Tell if the class list of Pyrefly is complete. Its type report leaves out a base class that it
//! cannot find, and does not state it. So this file counts the written bases. Remove the file when
//! the report states an unresolved base.
//! Upstream: <https://github.com/rapiddweller/archkeel/issues/3252>.

use std::collections::{HashMap, HashSet};

use ruff_python_ast::visitor::{walk_stmt, Visitor};
use ruff_python_ast::{Expr, Stmt};
use ruff_text_size::Ranged;

use super::scip::Anchor;
use crate::module::Module;
use crate::survey::declared::found::place;
use crate::survey::declared::members::slots;

#[derive(Default)]
pub(super) struct WrittenBases<'a> {
    file: &'a str,
    /// The places of the resolved bases that Pyrefly never lists.
    unlisted: HashSet<Anchor<'a>>,
    /// Base counts and literal `__slots__` names (`None` if computed), by class name place.
    pub(super) counts: HashMap<Anchor<'a>, usize>,
    pub(super) slots: HashMap<Anchor<'a>, Option<HashSet<String>>>,
}

impl<'a> Visitor<'a> for WrittenBases<'a> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        if let Stmt::ClassDef(node) = stmt {
            let listed = node.bases().iter().filter(|base| {
                let form = base.as_subscript_expr().map_or(*base, |base| &base.value);
                !self.unlisted.contains(&place(self.file, form.range()))
            });
            let class = place(self.file, node.name.range());
            self.slots.insert(class, slots(&node.body));
            // Nobody knows how many bases `*bases` writes.
            if !node.bases().iter().any(Expr::is_starred_expr) {
                self.counts.insert(class, listed.count());
            }
        }
        walk_stmt(self, stmt);
    }
}

impl<'a> WrittenBases<'a> {
    pub(super) fn read(&mut self, modules: &'a [Module]) {
        for module in modules {
            self.file = &module.rel;
            self.visit_body(&module.tree.body);
        }
    }

    /// `name` is the name that the link index of Pyrefly gives for the written `base`.
    pub(super) fn resolve(&mut self, name: &str, base: Anchor<'a>) {
        if let "typing.Generic" | "typing.Protocol" | "typing_extensions.Protocol" = name {
            self.unlisted.insert(base);
        }
    }

    /// Written base count and `__slots__` entry for the class at `key`.
    pub(super) fn lookup(
        &self,
        key: Anchor<'a>,
    ) -> (Option<usize>, Option<&Option<HashSet<String>>>) {
        (self.counts.get(&key).copied(), self.slots.get(&key))
    }
}
