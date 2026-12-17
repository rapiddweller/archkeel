// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Possible receiver identities only veto a proof. A shared spelling never grants one.

use std::collections::HashMap;

use super::aliases::{self, Receivers};
use super::{ClassWrites, RUNNERS};
use crate::module::Module;
use crate::survey::attribute_writer::WRITERS;
use crate::survey::{binders::Binders, guard::Guard};

use archkeel_facts::{data::ImportData, ImportFact, Record};
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Decorator, Expr, ExprContext, Operator, Stmt};

impl ClassWrites {
    // Keep a key or imported value pending until the reader proves its assignment.
    pub(in crate::survey) fn check_applications<T>(
        &mut self,
        read: impl Fn(&Self) -> T,
        proven: impl Fn(&T, &str) -> bool,
    ) -> T {
        let keys = std::mem::take(&mut self.receivers.pending_keys);
        let result = read(self);
        if self
            .receivers
            .applications
            .iter()
            .all(|name| proven(&result, name))
        {
            return result;
        }
        self.receivers.pending_keys = keys;
        read(self)
    }

    pub(in crate::survey) fn scan<'a>(
        modules: impl Iterator<Item = ((&'a Module, &'a Binders), &'a Guard)>,
        records: impl Iterator<Item = &'a Record<ImportFact>>,
        complete: bool,
    ) -> Self {
        let mut writes = Self {
            library_complete: complete,
            ..Self::default()
        };
        let mut imports = HashMap::<_, HashMap<_, Vec<_>>>::new();
        aliases::builtin_aliases(
            records.inspect(|record| {
                writes.receivers.import(record);
                let data = record.payload().data();
                if let Some(name) = &data.binding {
                    imports
                        .entry(data.source_module.as_str())
                        .or_default()
                        .entry(name.as_str())
                        .or_default()
                        .push(data);
                }
            }),
            [
                (&WRITERS, &mut writes.writer_aliases),
                (&RUNNERS, &mut writes.runner_aliases),
            ],
        );
        for ((module, binders), guard) in modules {
            writes.add_module(&module.tree, Some((module, binders)));
            if let Some(names) = imports.get(module.name.as_str()) {
                Uses {
                    receivers: &mut writes.receivers,
                    binders,
                    imports: names,
                    guard,
                }
                .module(module);
            }
        }
        writes.receivers.propagate();
        writes.runner |= writes.receivers.uses_builtin_runner();
        writes.library_complete &=
            !writes.can_replace_binding("isinstance") && !writes.can_replace_binding("issubclass");
        writes
    }

    // Passing OrderedDict as a factory does not expose the collections module itself.
    pub(in crate::survey) fn exposed_import(&self, target: &str) -> bool {
        self.receivers.exposed_imports.contains(target)
            || crate::names::packages(target)
                .any(|path| self.receivers.exposed_imports.contains(path))
            || target
                .rsplit_once('.')
                .is_some_and(|(_, name)| self.can_write(name))
    }

    /// Ask for the exported object name after resolving its origin. Check each dependency too.
    pub(in crate::survey) fn intact(&self, object: &str) -> bool {
        self.library_complete
            && !self.mutates(object)
            && !self.receivers.library_values.contains(object)
    }
}

struct Uses<'a> {
    receivers: &'a mut Receivers,
    binders: &'a Binders,
    imports: &'a HashMap<&'a str, Vec<&'a ImportData>>,
    guard: &'a Guard,
}

impl<'a> Uses<'a> {
    fn module(&mut self, module: &'a Module) {
        for stmt in &module.tree.body {
            let Some(name) = self.import_assignment(stmt) else {
                self.visit_stmt(stmt);
                continue;
            };
            self.receivers
                .applications
                .insert(format!("{}.{name}", module.name));
            self.receivers.pending_keys.insert(name.to_owned());
            if let Stmt::AnnAssign(node) = stmt {
                self.visit_annotation(&node.annotation);
            }
        }
    }

    fn import_assignment(&self, stmt: &'a Stmt) -> Option<&'a str> {
        let (targets, value) = crate::survey::value::assignment_parts(stmt)?;
        let [Expr::Name(name)] = targets.as_slice() else {
            return None;
        };
        match value? {
            Expr::Name(n) if self.imported(&n.id) && !self.module_binding(&n.id) => {
                Some(name.id.as_str())
            }
            Expr::Attribute(attr)
                if attr.attr.as_str() != "__dict__"
                    && matches!(&*attr.value, Expr::Name(n) if self.module_binding(&n.id)) =>
            {
                Some(name.id.as_str())
            }
            _ => None,
        }
    }

    fn call(&mut self, call: &'a ruff_python_ast::ExprCall) {
        self.operand(&call.func);
        if let Some((subject, target)) = aliases::type_check(call, self.binders) {
            self.visit_expr(subject);
            self.operand(target);
        } else {
            self.visit_arguments(&call.arguments);
        }
    }

    fn class_arguments(&mut self, args: &'a ruff_python_ast::Arguments) {
        // A second base can receive the entire tuple through __mro_entries__.
        let mut custom = args.args.len() > 1;
        for keyword in &args.keywords {
            match keyword.arg.as_ref().map(|name| name.as_str()) {
                Some("metaclass") => {
                    custom = true;
                    self.operand(&keyword.value);
                }
                name => {
                    custom |= name.is_none();
                    self.visit_keyword(keyword);
                }
            }
        }
        for base in &args.args {
            if custom {
                self.visit_expr(base);
            } else {
                self.operand(base);
            }
        }
    }

    fn imported(&self, name: &str) -> bool {
        self.imports.contains_key(name) || self.imports.contains_key("*")
    }

    fn module_binding(&self, name: &str) -> bool {
        self.imports
            .get(name)
            .is_some_and(|imports| imports.iter().any(|data| data.symbol.is_none()))
    }

    fn expose_name(&mut self, name: &str) {
        self.receivers.library_values.insert(name.to_owned());
        // Alias propagation also follows the inputs of a completed subscription.
        for data in self.imports.get(name).into_iter().flatten() {
            let module = data.target_module.as_str();
            let target = match &data.symbol {
                Some(symbol) => format!("{module}.{symbol}"),
                None => module.to_owned(),
            };
            self.receivers.exposed_imports.insert(target);
        }
    }

    fn expose_member(&mut self, mut expr: &Expr, member: &str) {
        while let Expr::Attribute(attr) = expr {
            expr = &attr.value;
        }
        let Expr::Name(root) = expr else { return };
        if self.imported(&root.id) {
            self.receivers.library_values.insert(member.to_owned());
            // A qualified private helper can change all proofs from its module.
            if self.module_binding(&root.id) {
                self.expose_name(&root.id);
            }
        }
    }

    // Only the immediate operand is safe. Calls in an annotation still pass their arguments.
    fn operand(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Name(_) => {}
            Expr::Attribute(a) if a.attr.as_str() != "__dict__" => self.operand(&a.value),
            _ => self.visit_expr(expr),
        }
    }

    fn type_part(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Subscript(sub) => {
                self.operand(&sub.value);
                // An arbitrary __getitem__ receives the key, even in an eager annotation.
                if aliases::builtin_type(&sub.value, self.binders) {
                    self.type_part(&sub.slice);
                } else {
                    self.visit_expr(&sub.slice);
                }
            }
            Expr::BinOp(op) if op.op == Operator::BitOr => {
                self.type_part(&op.left);
                self.type_part(&op.right);
            }
            Expr::Tuple(t) => t.elts.iter().for_each(|item| self.type_part(item)),
            _ => self.operand(expr),
        }
    }
}

impl<'a> Visitor<'a> for Uses<'a> {
    fn visit_annotation(&mut self, expr: &'a Expr) {
        self.type_part(expr);
    }

    fn visit_decorator(&mut self, decorator: &'a Decorator) {
        self.operand(&decorator.expression);
    }

    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        let node = match stmt {
            Stmt::If(node) if self.guard.holds(&node.test) => {
                self.visit_body(&node.body);
                for clause in &node.elif_else_clauses {
                    self.visit_elif_else_clause(clause);
                }
                return;
            }
            Stmt::ClassDef(node) => node,
            _ => return visitor::walk_stmt(self, stmt),
        };
        for decorator in &node.decorator_list {
            self.visit_decorator(decorator);
        }
        if let Some(params) = &node.type_params {
            self.visit_type_params(params);
        }
        if let Some(args) = &node.arguments {
            self.class_arguments(args);
        }
        self.visit_body(&node.body);
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Name(n) if n.ctx == ExprContext::Load && self.imported(&n.id) => {
                self.expose_name(&n.id);
            }
            Expr::Attribute(a) => {
                if a.attr.as_str() == "__dict__" {
                    self.receivers.escaped.visit_expr(&a.value);
                } else if a.ctx == ExprContext::Load {
                    self.expose_member(&a.value, a.attr.as_str());
                }
                self.operand(&a.value);
            }
            Expr::Call(call) => self.call(call),
            Expr::Subscript(_) => self.type_part(expr),
            _ => visitor::walk_expr(self, expr),
        }
    }
}
