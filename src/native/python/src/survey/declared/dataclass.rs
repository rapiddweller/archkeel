// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Prove the result of a standard dataclass decorator, including class recreation for slots.

use super::shape_names::Hidden;
use super::standard::Reader;
use crate::survey::annotation_forms::inert_annotation;
use crate::survey::bound::Bound;
use ruff_python_ast::{Expr, Stmt, StmtClassDef};

pub(super) fn proven(node: &StmtClassDef, deferred: bool, reader: &Reader<'_>) -> bool {
    let [decorator] = node.decorator_list.as_slice() else {
        return false;
    };
    let factory = match &decorator.expression {
        Expr::Call(call) if call.arguments.args.is_empty() => {
            if !call.arguments.keywords.iter().all(|option| {
                option
                    .arg
                    .as_ref()
                    .is_some_and(|arg| matches!(arg.as_str(), "frozen" | "slots" | "kw_only"))
                    && matches!(option.value, Expr::BooleanLiteral(_))
            }) {
                return false;
            }
            &*call.func
        }
        expr => expr,
    };
    let members = Bound::of(&node.body);
    let hidden = Hidden {
        names: members.names(),
        lazy: None,
    };
    let inert = |expr: Option<&Expr>| {
        deferred || inert_annotation(expr) || expr.is_some_and(|ty| reader.value(ty))
    };
    let fields = node.body.iter().all(|stmt| match stmt {
        Stmt::Pass(_) => true,
        Stmt::Expr(expr) => matches!(&*expr.value, Expr::StringLiteral(_)),
        Stmt::AnnAssign(field) => {
            matches!(&*field.target, Expr::Name(name) if name.id.starts_with(char::is_alphabetic))
                && inert(Some(&field.annotation))
                && field.value.as_deref().is_none_or(|value| {
                    value.is_literal_expr()
                        || matches!(value, Expr::Tuple(t) if t.elts.is_empty())
                        || reader.field_default(value, &hidden)
                })
        }
        Stmt::FunctionDef(method) => reader.method(method, deferred),
        _ => false,
    });
    fields
        && node.arguments.is_none()
        && node.type_params.is_none()
        && matches!(factory, Expr::Name(_))
        && reader.dataclass(factory)
        && super::kind::no_annotation_hooks(&members)
}
