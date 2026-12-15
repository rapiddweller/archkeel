// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Possible receiver identities only veto a proof. A shared spelling never grants one.

use super::aliases::Receivers;
use super::{aliases, ClassWrites, Expr, HashMap, ImportFact, Record, Stmt, RUNNERS, WRITERS};
use crate::module::Module;
use crate::survey::{binders::Binders, guard::Guard};

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Decorator, ExprContext, Operator};
use ruff_text_size::Ranged;

impl ClassWrites {
    pub(in crate::survey) fn scan<'a>(
        modules: impl Iterator<Item = ((&'a Module, &'a Binders), &'a Guard)>,
        records: impl Iterator<Item = &'a Record<ImportFact>>,
        complete: bool,
    ) -> Self {
        let mut writes = Self {
            library_complete: complete,
            ..Self::default()
        };
        let mut imports = HashMap::<_, HashMap<_, bool>>::new();
        aliases::builtin_aliases(
            records.inspect(|record| {
                writes.receivers.import(record);
                let data = record.payload().data();
                if let Some(name) = &data.binding {
                    imports
                        .entry(data.source_module.as_str())
                        .or_default()
                        .entry(name.as_str())
                        .and_modify(|module| *module |= data.symbol.is_none())
                        .or_insert(data.symbol.is_none());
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
                .visit_body(&module.tree.body);
            }
        }
        writes.receivers.propagate();
        writes.runner |= writes.receivers.uses_builtin_runner();
        writes.library_complete &=
            !writes.can_replace_binding("isinstance") && !writes.can_replace_binding("issubclass");
        writes
    }

    /// Ask for the exported object name after resolving its origin. Check each dependency too.
    pub(in crate::survey) fn intact(&self, object: &str) -> bool {
        self.library_complete
            && !self.mutates(object)
            && !self.receivers.library_values.contains(object)
    }
}

impl super::Walk<'_> {
    pub(super) fn store(&mut self, receiver: &Expr, name: &str) {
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
}

struct Uses<'a> {
    receivers: &'a mut Receivers,
    binders: &'a Binders,
    imports: &'a HashMap<&'a str, bool>,
    guard: &'a Guard,
}

// A type check passes its subject to the target's metaclass hooks.
// A shadowed callee or argument expansion has no privileged operand.
pub(super) fn type_check<'a>(
    call: &'a ruff_python_ast::ExprCall,
    binders: &Binders,
) -> Option<(&'a Expr, &'a Expr)> {
    let [subject, target] = call.arguments.args.as_ref() else {
        return None;
    };
    (call.arguments.keywords.is_empty()
        && !matches!(subject, Expr::Starred(_))
        && !matches!(target, Expr::Starred(_))
        && matches!(call.func.as_ref(), Expr::Name(n)
            if matches!(n.id.as_str(), "isinstance" | "issubclass") && binders.builtin_visible(&n.id)))
        .then_some((subject, target))
}

impl<'a> Uses<'a> {
    fn call(&mut self, call: &'a ruff_python_ast::ExprCall) {
        self.operand(&call.func);
        if let Some((subject, target)) = type_check(call, self.binders) {
            self.visit_expr(subject);
            self.operand(target);
        } else {
            self.visit_arguments(&call.arguments);
        }
    }

    fn class_arguments(&mut self, args: &'a ruff_python_ast::Arguments) {
        let mut custom = false;
        for keyword in &args.keywords {
            match keyword.arg.as_ref().map(|name| name.as_str()) {
                // Class construction calls the metaclass. Only its arguments escape.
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

    fn expose_member(&mut self, mut expr: &Expr, member: &str) {
        while let Expr::Attribute(attr) = expr {
            expr = &attr.value;
        }
        let Expr::Name(root) = expr else { return };
        if self.imported(&root.id) {
            self.receivers.library_values.insert(member.to_owned());
            // A qualified private helper can change all proofs from its module.
            if self.imports.get(root.id.as_str()) == Some(&true) {
                self.receivers.library_values.insert(root.id.to_string());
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
                self.receivers.library_values.insert(n.id.to_string());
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
