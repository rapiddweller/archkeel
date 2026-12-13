// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read written string comparison operands and name the forms that remain unread.

use archkeel_facts::vocab::ConstructForm;
use archkeel_facts::ConstructFact;
use ruff_python_ast::{CmpOp, Expr, ExprCompare, InterpolatedStringElement};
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

impl Walk<'_> {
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
