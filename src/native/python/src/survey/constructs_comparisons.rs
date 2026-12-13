// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read written string comparison operands and name the forms that remain unread.

use archkeel_facts::vocab::ConstructForm;
use archkeel_facts::ConstructFact;
use ruff_python_ast::{CmpOp, Expr, ExprCompare, InterpolatedStringElement, Stmt, UnaryOp};
use ruff_text_size::Ranged;

use super::super::walk::Walk;
use crate::survey::bound_kind::scalar_literal;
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

fn assignment(stmt: &Stmt) -> Option<(&[Expr], &Expr)> {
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
    pub(super) fn dictionary_rebinding_call(&self, stmt: &Stmt) -> bool {
        let Some((targets, value)) = assignment(stmt) else {
            return false;
        };
        matches!(value, Expr::Call(call) if !self.dictionary_lookup(&call.func))
            && targets.iter().any(|target| {
                matches!(target, Expr::Name(name)
                if self.dispatch_tables.contains(&(self.rows.owner.clone(), name.id.to_string())))
            })
    }

    pub(super) fn dictionary_dispatch(&mut self, stmt: &Stmt) {
        let Some((targets, value)) = assignment(stmt) else {
            return;
        };
        let table = matches!(value, Expr::Dict(_) if literal_member(value));
        let result = self.dictionary_lookup(value);
        for target in targets {
            let Expr::Name(target) = target else {
                continue;
            };
            let key = (self.rows.owner.clone(), target.id.to_string());
            self.dispatch_tables.remove(&key);
            self.dispatch_results.remove(&key);
            if table {
                self.dispatch_tables.insert(key);
            } else if result {
                self.dispatch_results.insert(key);
            }
        }
    }

    pub(super) fn dictionary_call(&mut self, expr: &Expr, call: &ruff_python_ast::ExprCall) {
        if self.dictionary_lookup(&call.func)
            || matches!(&*call.func, Expr::Name(name) if !self.dictionary_shadowed(name.id.as_str()) && self.dispatch_results.contains(
                &(self.rows.owner.clone(), name.id.to_string())
            ))
        {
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
        let Some((range, _)) = self.dispatch_condition else {
            return;
        };
        if !range.contains_range(expr.range()) {
            return;
        }
        let selected = self.dictionary_lookup(expr)
            || matches!(expr, Expr::Name(name) if name.ctx.is_load()
                && !self.dictionary_shadowed(name.id.as_str())
                && self.dispatch_results.contains(&(self.rows.owner.clone(), name.id.to_string())));
        if selected {
            self.dispatch_condition = Some((range, true));
        }
    }

    fn dictionary_shadowed(&self, name: &str) -> bool {
        self.dispatch_scopes
            .iter()
            .rev()
            .any(|scope| scope.defines(name))
    }

    pub(super) fn dictionary_lookup(&self, expr: &Expr) -> bool {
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
                Expr::Name(name) => {
                    !self.dictionary_shadowed(name.id.as_str())
                        && (self
                            .dispatch_tables
                            .contains(&(self.rows.owner.clone(), name.id.to_string()))
                            || (self.binders.count(name.id.as_str()) == Some(1)
                                && self.dispatch_tables.contains(&(
                                    self.rows.module.name.clone(),
                                    name.id.to_string(),
                                ))))
                }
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
