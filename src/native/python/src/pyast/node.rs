// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The class name and the source text of each operator, as CPython writes them.

use ruff_python_ast::{BoolOp, CmpOp, Operator, UnaryOp};

/// The class name and the source text of a binary operator.
pub(crate) fn operator(op: Operator) -> (&'static str, &'static str) {
    match op {
        Operator::Add => ("Add", "+"),
        Operator::Sub => ("Sub", "-"),
        Operator::Mult => ("Mult", "*"),
        Operator::MatMult => ("MatMult", "@"),
        Operator::Div => ("Div", "/"),
        Operator::Mod => ("Mod", "%"),
        Operator::Pow => ("Pow", "**"),
        Operator::LShift => ("LShift", "<<"),
        Operator::RShift => ("RShift", ">>"),
        Operator::BitOr => ("BitOr", "|"),
        Operator::BitXor => ("BitXor", "^"),
        Operator::BitAnd => ("BitAnd", "&"),
        Operator::FloorDiv => ("FloorDiv", "//"),
    }
}

/// The class name and the source text of a Boolean operator.
pub(crate) fn bool_op(op: BoolOp) -> (&'static str, &'static str) {
    match op {
        BoolOp::And => ("And", "and"),
        BoolOp::Or => ("Or", "or"),
    }
}

/// The class name and the source text of a unary operator.
pub(crate) fn unary_op(op: UnaryOp) -> (&'static str, &'static str) {
    match op {
        UnaryOp::Invert => ("Invert", "~"),
        UnaryOp::Not => ("Not", "not "),
        UnaryOp::UAdd => ("UAdd", "+"),
        UnaryOp::USub => ("USub", "-"),
    }
}

/// The class name and the source text of a comparison operator.
pub(crate) fn cmp_op(op: CmpOp) -> (&'static str, &'static str) {
    match op {
        CmpOp::Eq => ("Eq", "=="),
        CmpOp::NotEq => ("NotEq", "!="),
        CmpOp::Lt => ("Lt", "<"),
        CmpOp::LtE => ("LtE", "<="),
        CmpOp::Gt => ("Gt", ">"),
        CmpOp::GtE => ("GtE", ">="),
        CmpOp::Is => ("Is", "is"),
        CmpOp::IsNot => ("IsNot", "is not"),
        CmpOp::In => ("In", "in"),
        CmpOp::NotIn => ("NotIn", "not in"),
    }
}
