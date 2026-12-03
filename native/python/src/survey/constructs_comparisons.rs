// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read written string comparison operands and name the forms that remain unread.

use std::collections::HashMap;

use archkeel_facts::vocab::ConstructForm;
use archkeel_facts::ConstructFact;
use ruff_python_ast::{CmpOp, Expr, ExprCompare, Stmt};
use ruff_text_size::{Ranged, TextSize};

use super::super::walk::{ComparisonOperand, Walk};
use crate::survey::bound_kind::scalar_literal;
use crate::survey::support::Construct;
use crate::survey::value::assignment_parts;

pub(super) fn bindings(
    body: &[Stmt],
    unique: impl Fn(&str, TextSize) -> bool,
) -> HashMap<String, ComparisonOperand> {
    body.iter()
        .filter_map(|statement| {
            let (targets, value) = assignment_parts(statement)?;
            let [Expr::Name(name)] = targets.as_slice() else {
                return None;
            };
            let name = name.id.as_str();
            let value = value?;
            if !unique(name, statement.start()) {
                return None;
            }
            let operand = match value {
                Expr::StringLiteral(_) | Expr::BytesLiteral(_) => ComparisonOperand::StringLiteral,
                // A lookup key is not a written comparison operand.
                Expr::Subscript(item) if matches!(&*item.value, Expr::Name(_)) => {
                    ComparisonOperand::OtherWrittenForm
                }
                value if scalar_literal(value) => ComparisonOperand::OtherWrittenForm,
                _ => return None,
            };
            Some((name.to_owned(), operand))
        })
        .collect()
}

impl Walk<'_> {
    fn operand(&self, expr: &Expr) -> ComparisonOperand {
        match expr {
            Expr::StringLiteral(_) | Expr::BytesLiteral(_) => ComparisonOperand::StringLiteral,
            Expr::Name(name) => self
                .local_comparison_bindings
                .get(name.id.as_str())
                .or_else(|| self.module_comparison_bindings.get(name.id.as_str()))
                .copied()
                .unwrap_or(ComparisonOperand::Unread),
            // A read from a call result does not name a written constant of a module or class.
            Expr::Attribute(attr) if matches!(&*attr.value, Expr::Call(_)) => {
                ComparisonOperand::OtherWrittenForm
            }
            expr if scalar_literal(expr) => ComparisonOperand::OtherWrittenForm,
            _ => ComparisonOperand::Unread,
        }
    }

    pub(super) fn comparison(&mut self, node: &ExprCompare) {
        let mut found = false;
        let mut unread = false;
        for (op, pair) in node.ops.iter().zip(node.operands.windows(2)) {
            let operands = [self.operand(&pair[0]), self.operand(&pair[1])];
            if matches!(op, CmpOp::Eq | CmpOp::NotEq)
                && operands.contains(&ComparisonOperand::StringLiteral)
            {
                found = true;
            } else if operands != [ComparisonOperand::OtherWrittenForm; 2] {
                unread = true;
            }
        }
        if unread {
            self.rows.hide(Construct::StringLiteralCompare, node);
        }
        if found {
            let place = self.rows.module.location(node);
            let evidence = self.rows.module.evidence(self.rows.evidence, node);
            let name = Construct::StringLiteralCompare.word();
            let mut data = self.rows.data(name);
            data.form = Some(ConstructForm::Compare);
            self.rows.record(
                place,
                evidence,
                name,
                name,
                ConstructFact::StringLiteralCompare(data),
            );
        }
    }
}
