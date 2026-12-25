// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The attribute names that code stores on any value, for the lazy annotations of Python 3.14
//! (#1523, AD-802).
//!
//! On Python 3.14 a method annotation is evaluated when it is read, in the namespace of its class
//! (PEP 649). The namespace can get a name after the class statement: `Box.object = Hidden`,
//! `setattr(Box, "object", v)`, `type.__setattr__(Box, "object", v)`. A store does not say whether
//! its value is a class, so each attribute store counts. A store with a computed name, and a use
//! of `setattr` or `__setattr__` as a value, can write any name.

use std::collections::{HashMap, HashSet};

use super::attribute_writer::writer;
use super::binders::Binders;
use super::namespace::{namespace, read_of_namespace};
use crate::module::Module;
#[path = "class_write_aliases.rs"]
mod aliases;
#[path = "library_integrity.rs"]
mod library_integrity;

use ruff_python_ast::name::Name;
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{CmpOp, Expr, ExprCall, ExprContext, Identifier, ModModule, Stmt};
use ruff_text_size::Ranged;

/// The attribute names that the files store, or every name.
#[derive(Default)]
pub(crate) struct ClassWrites {
    names: HashSet<String>,
    receivers: aliases::Receivers,
    library_complete: bool,
    pub(super) writer_aliases: aliases::Aliases,
    runner_aliases: aliases::Aliases,
    // A second read may expose a class to opaque code. Counts only veto a
    // resolved construction. Matching names never establish identity.
    reads: HashMap<Name, usize>,
    // Extracting a value can expose a class even when the mapping is unchanged.
    indirect_read: bool,
    any: bool,
    /// An exposed namespace or a store through a computed key (AD-1640).
    mapping: bool,
    /// Eval checks the declared effects of code run from text separately (AD-1640).
    runner: bool,
}

/// The functions that run code from a text.
const RUNNERS: [&str; 3] = ["exec", "eval", "compile"];

impl ClassWrites {
    pub(super) fn written_owner(&self, name: &str) -> bool {
        !self.opens_namespace() && !self.can_write(name) && !self.receivers.direct.contains(name)
    }

    pub(super) fn projected_class(&self, target: &str) -> bool {
        target
            .rsplit_once('.')
            .is_some_and(|(_, name)| self.receivers.projected.contains(name))
    }

    pub(super) fn projected_write(&self, target: &str, member: &str) -> bool {
        target
            .rsplit_once('.')
            .is_some_and(|(_, name)| self.receivers.projected_write(name, member))
    }

    pub(super) fn stable_owner(&self, name: &str) -> bool {
        !self.opens_namespace() && !self.mutates(name)
    }

    /// An escaped class can acquire members without a visible attribute store.
    pub(super) fn closed_inventory(&self, name: &str) -> bool {
        self.names.is_empty() && self.stable_owner(name)
    }

    pub(super) fn mutates(&self, name: &str) -> bool {
        self.can_replace_binding(name) || self.receivers.contains(name)
    }

    /// Add the stores of one file.
    pub(super) fn add(&mut self, tree: &ModModule) {
        self.add_module(tree, None);
    }

    fn add_module(&mut self, tree: &ModModule, module: Option<(&Module, &Binders)>) {
        let mut walk = Walk {
            writes: self,
            module,
            function: None,
            in_annotation: false,
            postponed: future_annotations(tree),
            application: None,
        };
        for stmt in &tree.body {
            walk.application = module.and_then(|(module, _)| {
                let node = stmt.as_ann_assign_stmt()?;
                let target = node.target.as_name_expr()?;
                let value = node.value.as_deref()?.as_subscript_expr()?;
                Some((value.range(), format!("{}.{}", module.name, target.id)))
            });
            walk.visit_stmt(stmt);
        }
        // `from sys import modules` gives `sys.modules` a name that the walk does not follow.
        self.mapping |= imports_from(tree, "sys", "modules");
    }

    /// A local construction is usable only if the class has no executable
    /// hooks and a write through another name cannot change the result.
    pub(super) fn preserves_instance(&self, node: &ruff_python_ast::StmtClassDef) -> bool {
        !self.opens_namespace()
            && !self.indirect_read
            && self.reads.get(&node.name.id) == Some(&1)
            && ![
                "__new__",
                "__class__",
                "__getattribute__",
                "__bases__",
                "__init__",
            ]
            .iter()
            .any(|name| self.can_write(name))
            && node.arguments.is_none()
            && node.decorator_list.is_empty()
            && node.body.iter().all(|stmt| match stmt {
                Stmt::FunctionDef(f) => {
                    f.decorator_list.is_empty()
                        && !f.name.as_str().starts_with("__")
                        && !self.can_write(f.name.as_str())
                        // An earlier invocation could expose the class through self.
                        && f.body.iter().all(|stmt| match stmt {
                            Stmt::Pass(_) => true,
                            Stmt::Return(ret) => ret.value.as_deref().is_none_or(Expr::is_literal_expr),
                            Stmt::Expr(e) => matches!(&*e.value, Expr::StringLiteral(_)),
                            _ => false,
                        })
                }
                Stmt::Pass(_) => true,
                Stmt::Expr(e) => matches!(&*e.value, Expr::StringLiteral(_)),
                _ => false,
            })
    }

    /// Restrict instance shadowing checks to stores in the declaring class.
    pub(super) fn in_class(node: &ruff_python_ast::StmtClassDef) -> Self {
        let mut writes = Self::default();
        Walk {
            writes: &mut writes,
            module: None,
            function: None,
            in_annotation: false,
            postponed: false,
            application: None,
        }
        .visit_body(&node.body);
        writes
    }

    /// True when code runs from a text or changes a module namespace (`globals()[k] = v`): any
    /// name of the module, a class among them, can get another value.
    pub(crate) fn opens_namespace(&self) -> bool {
        self.any || self.mapping || self.runner
    }

    pub(super) fn can_replace_binding(&self, name: &str) -> bool {
        self.mapping || self.can_write(name)
    }

    /// True when the code writes exactly this name. A write with a computed name does not count.
    pub(super) fn writes_name(&self, name: &str) -> bool {
        self.names.contains(name)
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
    module: Option<(&'w Module, &'w Binders)>,
    function: Option<Name>,
    in_annotation: bool,
    postponed: bool,
    application: Option<(ruff_text_size::TextRange, String)>,
}

impl<'a> Visitor<'a> for Walk<'_> {
    fn visit_annotation(&mut self, expr: &'a Expr) {
        if !self.postponed {
            let outer = std::mem::replace(&mut self.in_annotation, true);
            self.visit_expr(expr);
            self.in_annotation = outer;
        }
    }

    fn visit_parameters(&mut self, parameters: &'a ruff_python_ast::Parameters) {
        if self.module.is_some() {
            for default in parameters.iter().filter_map(|p| p.default()) {
                self.writes.receivers.escaped.visit_expr(default);
            }
        }
        visitor::walk_parameters(self, parameters);
    }

    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        if let Some((_, binders)) = self.module {
            self.writes
                .receivers
                .aliases(stmt, binders, self.function.as_deref());
            if let Stmt::FunctionDef(node) = stmt {
                let outer = self.function.replace(node.name.id.clone());
                visitor::walk_stmt(self, stmt);
                self.function = outer;
                return;
            }
        }
        if let Stmt::ImportFrom(import) = stmt {
            for alias in &import.names {
                self.record_read(&alias.name.id);
            }
        }
        visitor::walk_stmt(self, stmt);
    }

    fn visit_comprehension(&mut self, node: &'a ruff_python_ast::Comprehension) {
        if self.module.is_some() {
            self.writes.receivers.assignment(&node.target, &node.iter);
        }
        visitor::walk_comprehension(self, node);
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        // This walk includes parameters, decorators, annotations and nested bodies.
        let read = match expr {
            Expr::Name(name) if name.ctx == ExprContext::Load => Some(&name.id),
            Expr::Attribute(attr) if attr.ctx == ExprContext::Load => Some(&attr.attr.id),
            _ => None,
        };
        if let Some(name) = read {
            self.record_read(name);
        }
        if let Some((_, binders)) = self.module {
            let application = self
                .application
                .as_ref()
                .filter(|(range, _)| range.contains_range(expr.range()))
                .map(|(_, name)| name.as_str());
            self.writes
                .receivers
                .expression(expr, binders, self.in_annotation, application);
        }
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
            Expr::Name(n)
                if RUNNERS.contains(&n.id.as_str())
                    || self.alias(expr, &self.writes.runner_aliases) =>
            {
                self.writes.runner = true
            }
            Expr::Attribute(a) if RUNNERS.contains(&a.attr.as_str()) => {
                self.writes.receivers.runner_owner(&a.value);
            }
            Expr::Attribute(node) if node.ctx != ExprContext::Load => {
                self.store(&node.value, node.attr.as_str());
                self.writes.names.insert(node.attr.to_string());
            }
            Expr::Call(node) if self.writer(&node.func) => {
                self.call(node);
                // The callee is read here; its arguments can hold more stores.
                self.visit_arguments(&node.arguments);
                return;
            }
            // A writer used as a value can be called with any name.
            _ if self.writer(expr) => self.writes.any = true,
            _ => {}
        }
        visitor::walk_expr(self, expr);
    }
}

impl Walk<'_> {
    fn store(&mut self, receiver: &Expr, name: &str) {
        self.writes.receivers.escaped.visit_expr(receiver);
        if !name.starts_with("__") || !name.ends_with("__") {
            return;
        }
        // A sole plain local class cannot be an imported metaclass or factory.
        let local = self.module.is_some_and(|(module, binders)| {
            let Expr::Name(n) = receiver else { return false };
            binders.count(&n.id) == Some(1) && module.tree.body.iter().any(|stmt| {
                matches!(stmt, Stmt::ClassDef(c) if c.name.id==n.id && c.end()<=receiver.start()
                    && c.decorator_list.is_empty() && c.arguments.is_none() && c.type_params.is_none())
            })
        });
        self.writes.library_complete &= local;
    }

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
                self.writes.receivers.escaped.visit_expr(&node.value);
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
    fn record_read(&mut self, name: &Name) {
        let id = name.as_str();
        self.writes.indirect_read |= super::hazards_names::BUILTIN_TROJAN_HORSES.contains(&id)
            || (id.starts_with("__") && id.ends_with("__"))
            || matches!(id, "vars" | "getattr" | "f_globals" | "f_locals");
        if !self.writes.indirect_read {
            *self.writes.reads.entry(name.clone()).or_default() += 1;
        }
    }

    /// A namespace that a statement reads: its receiver and arguments can still hold a store.
    fn read(&mut self, expr: &Expr) {
        self.writes.indirect_read = true;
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

    fn writer(&self, expr: &Expr) -> bool {
        writer(expr) || self.alias(expr, &self.writes.writer_aliases)
    }

    fn alias(&self, expr: &Expr, aliases: &aliases::Aliases) -> bool {
        let names = self
            .module
            .and_then(|(module, _)| aliases.get(&module.name));
        matches!(expr, Expr::Name(n) if names.is_some_and(|set| set.contains(n.id.as_str())))
    }

    /// A call of a writer: the literal name in its first two arguments, or any name.
    fn call(&mut self, node: &ExprCall) {
        if let Expr::Attribute(attr) = &*node.func {
            self.writes.receivers.escaped.visit_expr(&attr.value);
        }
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
                if let Some(first) = node.arguments.args.first() {
                    self.store(first, &name);
                }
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
