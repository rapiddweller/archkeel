// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Literal class attributes shared by member discovery and annotation evidence.

use ruff_python_ast::{Expr, Number, Stmt, UnaryOp};

/// Only a single, ordinary name can supply a literal enum member.
pub(super) fn enum_member(stmt: &Stmt) -> Option<(&str, &Expr)> {
    let Stmt::Assign(assign) = stmt else {
        return None;
    };
    let [Expr::Name(name)] = assign.targets.as_slice() else {
        return None;
    };
    let name = name.id.as_str();
    (!name.starts_with('_') && name != "mro" && constant(&assign.value))
        .then_some((name, &assign.value))
}

/// The value of an enum literal, so that `R = 1; S = 1` is seen as an alias. Only a string and an
/// integer have a key: `1`, `1.0` and `True` are one value, so a float, a bool, bytes, `None` and
/// a tuple leave the enum open.
pub(super) fn value_key(value: &Expr) -> Option<String> {
    match value {
        Expr::StringLiteral(node) => Some(format!("s:{}", node.value.to_str())),
        Expr::NumberLiteral(node) => int_key(&node.value, ""),
        Expr::UnaryOp(node) => match (&node.op, &*node.operand) {
            (UnaryOp::USub, Expr::NumberLiteral(inner)) => int_key(&inner.value, "-"),
            _ => None,
        },
        _ => None,
    }
}

fn int_key(number: &Number, sign: &str) -> Option<String> {
    match number {
        Number::Int(value) if value.to_string() == "0" => Some("i:0".to_owned()),
        Number::Int(value) => Some(format!("i:{sign}{value}")),
        _ => None,
    }
}

pub(super) fn constant(value: &Expr) -> bool {
    match value {
        Expr::StringLiteral(_)
        | Expr::NumberLiteral(_)
        | Expr::BooleanLiteral(_)
        | Expr::NoneLiteral(_)
        | Expr::BytesLiteral(_) => true,
        Expr::UnaryOp(node) => {
            matches!(node.op, UnaryOp::USub | UnaryOp::UAdd)
                && matches!(&*node.operand, Expr::NumberLiteral(_))
        }
        Expr::Tuple(node) => node.elts.iter().all(constant),
        _ => false,
    }
}
