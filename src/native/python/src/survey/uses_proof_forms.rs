// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Closed uses of a direct class binding (AD-3947). The caller checks identity and coverage.

use std::collections::HashSet;

use ruff_python_ast::{Expr, ExprCall, ExprName, Stmt, StmtClassDef, StmtFunctionDef};

use crate::survey::call_count::builtin_exception;

/// Other builtins can add data descriptors, for example `OSError.filename`.
pub(in crate::survey::uses) fn fixed_base(name: &str) -> bool {
    matches!(
        name,
        "object" | "BaseException" | "Exception" | "ValueError"
    )
}

pub(super) fn simple_base(class: &StmtClassDef) -> bool {
    class.arguments.as_ref().is_none_or(|args| {
        args.keywords.is_empty()
            && matches!(&*args.args, [Expr::Name(base)] if fixed_base(base.id.as_str()))
    })
}

fn docstring(stmt: &Stmt) -> bool {
    matches!(stmt, Stmt::Expr(node) if matches!(&*node.value, Expr::StringLiteral(_)))
}

/// Exclude hooks, descriptors and code that gives the receiver to another caller.
pub(super) fn plain_class(body: &[Stmt]) -> Option<HashSet<String>> {
    let mut methods = HashSet::new();
    for stmt in body {
        match stmt {
            Stmt::FunctionDef(method) if plain_method(method) => {
                methods.insert(method.name.to_string());
            }
            Stmt::Pass(_) => {}
            _ if docstring(stmt) => {}
            _ => return None,
        }
    }
    Some(methods)
}

fn plain_method(method: &StmtFunctionDef) -> bool {
    let Some(receiver) = method.parameters.args.first() else {
        return false;
    };
    let own_write = |stmt: &Stmt| {
        matches!(stmt, Stmt::Assign(node)
        if (node.value.is_literal_expr() || matches!(&*node.value, Expr::Name(value)
            if method.parameters.args.iter().skip(1).any(|p| p.parameter.name.id == value.id)))
            && matches!(node.targets.as_slice(), [Expr::Attribute(field)]
            if !field.attr.as_str().starts_with("__") &&
            matches!(&*field.value, Expr::Name(n) if n.id == receiver.parameter.name.id)))
    };
    (method.name.as_str() == "__init__" || !method.name.as_str().starts_with("__"))
        && method.decorator_list.is_empty()
        && !method.is_async
        && method.parameters.len() == method.parameters.args.len()
        && method.parameters.args.iter().all(|p| {
            p.default.as_deref().is_none_or(Expr::is_literal_expr)
                && p.parameter
                    .annotation
                    .as_deref()
                    .is_none_or(|a| matches!(a, Expr::Name(_) | Expr::StringLiteral(_)))
        })
        && receiver.default.is_none()
        && method
            .returns
            .as_deref()
            .is_none_or(|expr| matches!(expr, Expr::NoneLiteral(_)))
        && method
            .body
            .iter()
            .all(|stmt| docstring(stmt) || own_write(stmt) || matches!(stmt, Stmt::Pass(_)))
}

pub(super) fn direct_call(stmt: &Stmt) -> Option<(Option<&ExprName>, &ExprCall)> {
    let (target, value) = match stmt {
        Stmt::Expr(node) => (None, &*node.value),
        Stmt::Assign(node) => {
            let [Expr::Name(target)] = node.targets.as_slice() else {
                return None;
            };
            (Some(target), &*node.value)
        }
        Stmt::AnnAssign(node) => (Some(node.target.as_name_expr()?), node.value.as_deref()?),
        Stmt::Raise(node) if node.cause.is_none() => (None, node.exc.as_deref()?),
        _ => return None,
    };
    Some((target, value.as_call_expr()?))
}

pub(super) fn type_check<'a>(
    call: &'a ExprCall,
    imported: &HashSet<String>,
) -> Option<(&'a str, &'a Expr, &'a str)> {
    let func = call.func.as_name_expr()?.id.as_str();
    let [value, Expr::Name(class)] = &*call.arguments.args else {
        return None;
    };
    if !matches!(func, "isinstance" | "issubclass") || !call.arguments.keywords.is_empty() {
        return None;
    }
    let class = class.id.as_str();
    let builtin_base = func == "issubclass"
        && (class == "object" || builtin_exception(class))
        && matches!(value, Expr::Name(n) if imported.contains(n.id.as_str()));
    (imported.contains(class) || builtin_base).then_some((func, value, class))
}
