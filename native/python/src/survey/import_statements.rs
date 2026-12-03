// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The statement walk that supplies the scope and guard of each written import.

use ruff_python_ast::{Alias, Stmt};

use super::Collector;
use crate::module::{first_part, Module};

/// The package that a relative import of the module starts from.
pub(super) fn owning_package(module: &Module) -> &str {
    if module.is_init() {
        return &module.name;
    }
    module
        .name
        .rsplit_once('.')
        .map_or("", |(package, _)| package)
}

/// The module that `import a.b` binds: `a`, or `a.b` under an `as` name.
pub(super) fn import_target(alias: &Alias) -> &str {
    let name = alias.name.as_str();
    if alias.asname.is_some() {
        name
    } else {
        first_part(name)
    }
}

impl Collector<'_, '_> {
    pub(super) fn body(&mut self, body: &[Stmt], module_level: bool, guarded: bool) {
        for statement in body {
            self.statement(statement, module_level, guarded);
        }
    }

    fn statement(&mut self, statement: &Stmt, level: bool, guarded: bool) {
        match statement {
            Stmt::Import(_) | Stmt::ImportFrom(_) => self.import(statement, level, guarded),
            Stmt::If(node) => {
                self.body(&node.body, level, guarded || self.guard.holds(&node.test));
                for clause in &node.elif_else_clauses {
                    let test = clause
                        .test
                        .as_ref()
                        .is_some_and(|test| self.guard.holds(test));
                    self.body(&clause.body, level, guarded || test);
                }
            }
            Stmt::FunctionDef(node) => self.body(&node.body, false, guarded),
            Stmt::ClassDef(node) => self.body(&node.body, false, guarded),
            Stmt::For(node) => {
                self.body(&node.body, level, guarded);
                self.body(&node.orelse, level, guarded);
            }
            Stmt::While(node) => {
                self.body(&node.body, level, guarded);
                self.body(&node.orelse, level, guarded);
            }
            Stmt::With(node) => self.body(&node.body, level, guarded),
            Stmt::Try(node) => {
                self.body(&node.body, level, guarded);
                for handler in &node.handlers {
                    let ruff_python_ast::ExceptHandler::ExceptHandler(handler) = handler;
                    self.body(&handler.body, level, guarded);
                }
                self.body(&node.orelse, level, guarded);
                self.body(&node.finalbody, level, guarded);
            }
            Stmt::Match(node) => {
                for case in &node.cases {
                    self.body(&case.body, level, guarded);
                }
            }
            _ => {}
        }
    }
}
