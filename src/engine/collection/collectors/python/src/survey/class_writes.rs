// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The writes in one module that can prevent proof of its own state (AD-3647).

use std::collections::HashSet;

use super::attribute_writer::writer;
use super::namespace::{namespace, read_of_namespace};

use ruff_python_ast::name::Name;
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{CmpOp, Expr, ExprCall, ExprContext, Identifier, ModModule, Stmt};

/// The attribute names that the files store, or every name.
#[derive(Default)]
pub(crate) struct ClassWrites {
    names: HashSet<String>,
    any: bool,
    /// An exposed namespace or a store through a computed key (AD-1640).
    mapping: bool,
    /// Eval checks the declared effects of code run from text separately (AD-1640).
    runner: bool,
}

/// The functions that run code from a text.
const RUNNERS: [&str; 3] = ["exec", "eval", "compile"];

impl ClassWrites {
    /// Add the stores of one file.
    pub(super) fn add(&mut self, tree: &ModModule) {
        Walk {
            writes: self,
            postponed: future_annotations(tree),
        }
        .visit_body(&tree.body);
        // `from sys import modules` gives `sys.modules` a name that the walk does not follow.
        self.mapping |= imports_from(tree, "sys", "modules");
    }

    /// True when code runs from a text or changes a module namespace (`globals()[k] = v`): any
    /// name of the module, a class among them, can get another value.
    pub(crate) fn opens_namespace(&self) -> bool {
        self.any || self.mapping || self.runner
    }

    /// True when a class namespace can get `name` after the class statement.
    pub(crate) fn can_write(&self, name: &str) -> bool {
        self.any || self.names.contains(name)
    }
}

/// True when the module has `from __future__ import annotations`: its annotations are strings.
pub(crate) fn future_annotations(tree: &ModModule) -> bool {
    imports_from(tree, "__future__", "annotations")
}

/// True when the module body has `from <module> import <name>`, with or without an alias.
fn imports_from(tree: &ModModule, module: &str, name: &str) -> bool {
    tree.body.iter().any(|stmt| {
        matches!(stmt, Stmt::ImportFrom(node) if node.level == 0
            && node.module.as_ref().is_some_and(|found| Identifier::as_str(found) == module)
            && node.names.iter().any(|found| Identifier::as_str(&found.name) == name))
    })
}

struct Walk<'w> {
    writes: &'w mut ClassWrites,
    postponed: bool,
}

impl<'a> Visitor<'a> for Walk<'_> {
    fn visit_annotation(&mut self, expr: &'a Expr) {
        if !self.postponed {
            self.visit_expr(expr);
        }
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        if self.namespace_form(expr) {
            return;
        }
        match expr {
            // A read of a namespace: an item load, or a method that does not change it.
            Expr::Subscript(node) if node.ctx == ExprContext::Load && namespace(&node.value) => {
                self.read(expr);
                return;
            }
            Expr::Call(node) if read_of_namespace(&node.func) => {
                self.read(&node.func);
                self.visit_arguments(&node.arguments);
                return;
            }
            // Any other use of a namespace can change it, and so can code run from a text.
            _ if namespace(expr) => self.writes.mapping = true,
            Expr::Name(n) if RUNNERS.contains(&n.id.as_str()) => self.writes.runner = true,
            Expr::Attribute(node) if node.ctx != ExprContext::Load => {
                self.writes.names.insert(node.attr.to_string());
            }
            Expr::Call(node) if writer(&node.func) => {
                self.call(node);
                // The callee is read here; its arguments can hold more stores.
                self.visit_arguments(&node.arguments);
                return;
            }
            // A writer used as a value can be called with any name.
            _ if writer(expr) => self.writes.any = true,
            _ => {}
        }
        visitor::walk_expr(self, expr);
    }
}

impl Walk<'_> {
    /// The forms that read a namespace or store a name through it, with their own rules (AD-1640).
    /// True when the form is handled and its parts are walked.
    fn namespace_form(&mut self, expr: &Expr) -> bool {
        match expr {
            // A store with a literal key writes that name only: `sys.modules["cx_Oracle"] = x`
            // changes no `Any`. A computed key can write any name.
            Expr::Subscript(node) if node.ctx != ExprContext::Load && namespace(&node.value) => {
                match &*node.slice {
                    Expr::StringLiteral(key) => {
                        self.writes.names.insert(key.value.to_str().to_owned());
                    }
                    _ => self.writes.mapping = true,
                }
                self.read(&node.value);
                self.visit_expr(&node.slice);
            }
            // `eval` and `exec` on a fresh namespace store no name of the repository: the site is a
            // trojan horse that a declaration must bound (#2239, AD-1640).
            Expr::Call(node) if fresh_runner(node) => self.visit_arguments(&node.arguments),
            // `f(**o.__dict__)` and `{**o.__dict__}` read a namespace into a new mapping.
            Expr::Call(node) if splats_a_namespace(&node.arguments.keywords) => {
                self.visit_expr(&node.func);
                for argument in &node.arguments.args {
                    self.visit_expr(argument);
                }
                for keyword in &node.arguments.keywords {
                    self.splat_or_visit(keyword.arg.is_none(), &keyword.value);
                }
            }
            // `"k" in sys.modules` reads the mapping.
            Expr::Compare(node)
                if node
                    .ops
                    .iter()
                    .all(|op| matches!(op, CmpOp::In | CmpOp::NotIn))
                    && node.operands.iter().skip(1).any(namespace) =>
            {
                for (position, operand) in node.operands.iter().enumerate() {
                    self.splat_or_visit(position > 0 && namespace(operand), operand);
                }
            }
            Expr::Dict(node)
                if node
                    .items
                    .iter()
                    .any(|item| item.key.is_none() && namespace(&item.value)) =>
            {
                self.visit_items(&node.items);
            }
            _ => return false,
        }
        true
    }

    fn visit_items(&mut self, items: &[ruff_python_ast::DictItem]) {
        for item in items {
            self.visit_key(item.key.as_ref());
            self.splat_or_visit(item.key.is_none(), &item.value);
        }
    }

    fn visit_key(&mut self, key: Option<&Expr>) {
        if let Some(key) = key {
            self.visit_expr(key);
        }
    }

    fn splat_or_visit(&mut self, splat: bool, value: &Expr) {
        if splat {
            self.read(value);
        } else {
            self.visit_expr(value);
        }
    }
}

impl Walk<'_> {
    /// A namespace that a statement reads: its receiver and arguments can still hold a store.
    fn read(&mut self, expr: &Expr) {
        match expr {
            Expr::Attribute(node) if namespace(expr) => self.read(&node.value),
            Expr::Subscript(node) if namespace(expr) => {
                self.read(&node.value);
                self.visit_expr(&node.slice);
            }
            Expr::Call(node) if namespace(expr) => self.visit_arguments(&node.arguments),
            _ => self.visit_expr(expr),
        }
    }

    /// A call of a writer: the literal name in its first two arguments, or any name.
    fn call(&mut self, node: &ExprCall) {
        let literal = node
            .arguments
            .args
            .iter()
            .take(2)
            .find_map(|argument| match argument {
                Expr::StringLiteral(text) => Some(text.value.to_str().to_owned()),
                _ => None,
            });
        match literal {
            Some(name) => {
                self.writes.names.insert(name);
            }
            None => self.writes.any = true,
        }
    }
}

/// `eval` or `exec` whose mappings are dict displays without a spread: the code gets no name of the
/// repository (the class `fresh` of #2239, stricter: a `**` can copy the names of a module).
fn fresh_runner(call: &ExprCall) -> bool {
    use archkeel_facts::vocab::SiteNamespace;
    let named = matches!(&*call.func, Expr::Name(name)
        if matches!(Name::as_str(&name.id), "eval" | "exec"));
    let spread = |expr: &Expr| matches!(expr, Expr::Dict(node) if node.items.iter().any(|item| item.key.is_none()));
    let mappings = call
        .arguments
        .args
        .iter()
        .skip(1)
        .chain(call.arguments.keywords.iter().map(|keyword| &keyword.value));
    named
        && super::hazards::namespace_of(call, &|_| true) == SiteNamespace::Fresh
        && !{ mappings }.any(spread)
}

/// A keyword `**x` whose value is a namespace.
fn splats_a_namespace(keywords: &[ruff_python_ast::Keyword]) -> bool {
    keywords
        .iter()
        .any(|keyword| keyword.arg.is_none() && namespace(&keyword.value))
}

#[cfg(test)]
#[path = "../../tests/unit/survey/class_writes_tests.rs"]
mod tests;
