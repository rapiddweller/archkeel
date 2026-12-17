// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read written string comparison operands and name the forms that remain unread.

use archkeel_facts::vocab::ConstructForm;
use archkeel_facts::ConstructFact;
use ruff_python_ast::{CmpOp, Expr, ExprCompare, InterpolatedStringElement, Stmt, UnaryOp};
use ruff_text_size::Ranged;

use super::super::walk::{Binding, Bindings, Walk};
use crate::module::import_bindings;
use crate::survey::bound_kind::scalar_literal;
use crate::survey::module_scopes::{owner, Scope};
use crate::survey::support::Construct;

fn text(expr: &Expr) -> bool {
    match expr {
        Expr::StringLiteral(_) | Expr::BytesLiteral(_) => true,
        Expr::FString(node) => node
            .value
            .elements()
            .all(|e| matches!(e, InterpolatedStringElement::Literal(_))),
        _ => false,
    }
}

fn empty_text(expr: &Expr) -> bool {
    match expr {
        Expr::StringLiteral(node) => node.value.to_str().is_empty(),
        Expr::BytesLiteral(node) => node.value.is_empty(),
        Expr::FString(node) => node.value.is_empty_literal(),
        _ => false,
    }
}

fn fixed_key(expr: &Expr) -> bool {
    scalar_literal(expr)
        || text(expr)
        || matches!(expr, Expr::EllipsisLiteral(_))
        || matches!(expr, Expr::UnaryOp(node)
            if matches!(node.op, UnaryOp::UAdd | UnaryOp::USub | UnaryOp::Invert)
                && matches!(&*node.operand, Expr::NumberLiteral(_)))
        || matches!(expr, Expr::Tuple(node) if node.elts.iter().all(fixed_key))
}

/// AD-3910: `==` or `!=` against empty text asks if a value is absent. It names no tag.
/// `__name__ == "__main__"` is the entry-point guard of a module, but only while no binder in the
/// module rebinds `__name__` (`name_unbound`). Both are read and not sites.
fn not_dispatch(op: &CmpOp, pair: &[Expr], name_unbound: bool) -> bool {
    if !matches!(op, CmpOp::Eq | CmpOp::NotEq) {
        return false;
    }
    let entry_guard = |name: &Expr, other: &Expr| {
        matches!(name, Expr::Name(n) if n.id.as_str() == "__name__")
            && matches!(other, Expr::StringLiteral(s) if s.value.to_str() == "__main__")
    };
    pair.iter().any(empty_text)
        || (name_unbound && (entry_guard(&pair[0], &pair[1]) || entry_guard(&pair[1], &pair[0])))
}

fn literal_member(expr: &Expr) -> bool {
    match expr {
        Expr::Tuple(node) => node.elts.iter().any(text),
        Expr::List(node) => node.elts.iter().any(text),
        Expr::Set(node) => node.elts.iter().any(text),
        Expr::Dict(node) => node
            .items
            .iter()
            .filter_map(|item| item.key.as_ref())
            .any(text),
        _ => false,
    }
}

fn known_non_binding(expr: &Expr) -> bool {
    scalar_literal(expr)
        || matches!(expr, Expr::Attribute(attr) if matches!(&*attr.value, Expr::Call(_)))
}

pub(super) fn assignment(stmt: &Stmt) -> Option<(&[Expr], &Expr)> {
    match stmt {
        Stmt::Assign(assign) => Some((&assign.targets, &assign.value)),
        Stmt::AnnAssign(assign) => assign
            .value
            .as_deref()
            .map(|value| (std::slice::from_ref(&*assign.target), value)),
        _ => None,
    }
}

impl Walk<'_> {
    pub(super) fn enter_scope(&mut self, scope: Scope, body: &[Stmt]) {
        self.dispatch_scopes.push(scope);
        self.dispatch_bindings.push(Bindings::default());
        // A nested function can run after the enclosing body has finished.
        for stmt in body {
            if let Some((targets, value)) = assignment(stmt) {
                self.bind_targets(targets, self.binding(value));
            } else {
                self.bind_definition(stmt);
            }
        }
        if let Some(frame) = self.dispatch_bindings.last_mut() {
            frame.deferred = std::mem::take(&mut frame.current);
        }
    }

    pub(super) fn leave_scope(&mut self) {
        self.dispatch_bindings.pop();
        self.dispatch_scopes.pop();
    }

    pub(super) fn invalidate(&mut self, name: &str) {
        if let Some(frame) = self.dispatch_bindings.last_mut() {
            frame.current.insert(name.to_owned(), Binding::Other);
        }
    }

    pub(super) fn bind_definition(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::FunctionDef(node) => self.invalidate(node.name.as_str()),
            Stmt::ClassDef(node) => self.invalidate(node.name.as_str()),
            _ => import_bindings(stmt)
                .iter()
                .for_each(|name| self.invalidate(name)),
        }
    }

    fn visible(&self, name: &str) -> Option<Binding> {
        // A global or nonlocal write affects this path, not every caller of the function.
        if let Some(binding) = self.dispatch_bindings.last()?.current.get(name) {
            return Some(*binding);
        }
        let scopes = if self.dispatch_scopes.last().is_some_and(Scope::is_class) {
            &self.dispatch_scopes[..self.dispatch_scopes.len() - 1]
        } else {
            &self.dispatch_scopes
        };
        let at = owner(scopes, name)?;
        let frame = self.dispatch_bindings.get(at)?;
        if self.dispatch_scopes[at + 1..]
            .iter()
            .any(Scope::is_function)
        {
            if let Some(binding) = frame.deferred.get(name) {
                return Some(*binding);
            }
        }
        frame.current.get(name).copied()
    }

    pub(super) fn binding(&self, value: &Expr) -> Binding {
        match value {
            Expr::Dict(_) if literal_member(value) => Binding::Table,
            Expr::Name(name) => self.visible(name.id.as_str()).unwrap_or(Binding::Other),
            Expr::Named(node) => self.binding(&node.value),
            _ if self.dictionary_lookup(value) => Binding::Selection,
            _ => Binding::Other,
        }
    }

    pub(super) fn bind_targets(&mut self, targets: &[Expr], binding: Binding) {
        let Some(frame) = self.dispatch_bindings.last_mut() else {
            return;
        };
        for target in targets.iter().filter_map(Expr::as_name_expr) {
            frame.current.insert(target.id.to_string(), binding);
        }
    }

    pub(super) fn rebinding_call(&self, targets: &[Expr], value: &Expr) -> bool {
        matches!(value, Expr::Call(_))
            && targets
                .iter()
                .any(|target| self.binding(target) == Binding::Table)
    }

    pub(super) fn dictionary_call(&mut self, expr: &Expr, call: &ruff_python_ast::ExprCall) {
        if self.binding(&call.func) == Binding::Selection {
            self.dictionary_site(expr);
        }
    }

    pub(super) fn dictionary_site(&mut self, node: &impl Ranged) {
        let name = Construct::StringLiteralCompare.word();
        self.rows.record(
            node,
            name,
            name,
            ConstructFact::StringLiteralCompare(self.rows.data(name)),
        );
    }

    pub(super) fn dictionary_observe(&mut self, expr: &Expr) {
        if let Expr::Name(name) = expr {
            if !name.ctx.is_load() {
                self.invalidate(name.id.as_str());
                return;
            }
        }
        if self.dispatch_condition == Some(false) && self.binding(expr) == Binding::Selection {
            self.dispatch_condition = Some(true);
        }
    }

    fn dictionary_lookup(&self, expr: &Expr) -> bool {
        let (table, key) = match expr {
            Expr::Subscript(node) => (&*node.value, &*node.slice),
            Expr::Call(node) => {
                let Expr::Attribute(attr) = &*node.func else {
                    return false;
                };
                let Some(key) = node.arguments.args.first() else {
                    return false;
                };
                if attr.attr.as_str() != "get" {
                    return false;
                }
                (&*attr.value, key)
            }
            _ => return false,
        };
        !fixed_key(key)
            && match table {
                Expr::Dict(_) => literal_member(table),
                Expr::Name(name) => self.visible(name.id.as_str()) == Some(Binding::Table),
                _ => false,
            }
    }

    fn written_comparison(&mut self, node: &impl Ranged, form: ConstructForm) {
        let name = Construct::StringLiteralCompare.word();
        let mut data = self.rows.data(name);
        data.form = Some(form);
        self.rows
            .record(node, name, name, ConstructFact::StringLiteralCompare(data));
    }

    pub(super) fn value_pattern(&mut self, value: &Expr) {
        if text(value) {
            self.written_comparison(value, ConstructForm::Match);
        } else if !scalar_literal(value) {
            self.rows.hide(Construct::StringLiteralCompare, value);
        }
    }

    pub(super) fn comparison(&mut self, node: &ExprCompare) {
        let mut found = None;
        let mut unread = false;
        let name_unbound = self.binders.count("__name__") == Some(0);
        for (op, pair) in node.ops.iter().zip(node.operands.windows(2)) {
            if not_dispatch(op, pair, name_unbound) {
                continue;
            }
            let membership = matches!(op, CmpOp::In | CmpOp::NotIn);
            // A direct text operand wins even beside a number. Otherwise a scalar
            // comparison such as amount > 0 has no literal text vocabulary.
            let scalar = !membership && pair.iter().any(scalar_literal);
            let direct = pair.iter().any(text);
            if membership && (direct || literal_member(&pair[1])) {
                found.get_or_insert(ConstructForm::Membership);
            } else if direct {
                found.get_or_insert(ConstructForm::Compare);
            } else if !scalar && !pair.iter().all(known_non_binding) {
                unread = true;
            }
        }
        if unread {
            self.rows.hide(Construct::StringLiteralCompare, node);
        }
        if let Some(form) = found {
            self.written_comparison(node, form);
        }
    }
}
