// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The lazy `__getattr__` of a package that names each export in a branch (#2232):
//!
//! ```python
//! def __getattr__(name):
//!     if name == "app":
//!         from ._app import app
//!         return app
//!     raise AttributeError(name)
//! ```
//!
//! This is the same lazy export as the table form (AD-654, `lazy_return.rs`), with the keys in the
//! `if` tests and the targets in the `from` statements. The function must be exactly a list of such
//! branches and one final `raise AttributeError(...)`: any other statement, test or call can run
//! code or return another value, so the whole function is unproven. A key is proven when its value
//! is the name that its own `from` statement binds. The identity is the binding, never the spelling
//! of a name or a decorator.

use ruff_python_ast::{
    CmpOp, Expr, FStringPartRef, InterpolatedStringElement, Stmt, StmtFunctionDef,
};

/// One branch: the key, and the module and name of its `from` statement.
pub(super) struct Branch {
    pub key: String,
    pub level: u32,
    pub module: String,
    pub name: String,
}

/// The branches of the function, or `None` when it has another form.
pub(super) fn branches(
    function: &StmtFunctionDef,
    free: &dyn Fn(&str) -> bool,
) -> Option<Vec<Branch>> {
    let parameter = plain_parameter(function)?;
    let (last, branches) = function.body.split_last()?;
    if !raises_attribute_error(last, &parameter, free) {
        return None;
    }
    let found: Vec<Branch> = branches
        .iter()
        .map(|stmt| branch(stmt, &parameter))
        .collect::<Option<_>>()?;
    let mut keys: Vec<&str> = found.iter().map(|item| item.key.as_str()).collect();
    keys.sort_unstable();
    keys.dedup();
    (!found.is_empty() && keys.len() == found.len()).then_some(found)
}

/// The name of the one plain positional parameter.
fn plain_parameter(function: &StmtFunctionDef) -> Option<String> {
    let parameters = &function.parameters;
    let one = parameters.posonlyargs.is_empty()
        && parameters.args.len() == 1
        && parameters.vararg.is_none()
        && parameters.kwonlyargs.is_empty()
        && parameters.kwarg.is_none();
    let parameter = parameters.args.first().filter(|_| one)?;
    parameter
        .default
        .is_none()
        .then(|| parameter.parameter.name.to_string())
}

/// `if parameter == "key": from m import n [as a]; return a` with no `else`.
fn branch(stmt: &Stmt, parameter: &str) -> Option<Branch> {
    let Stmt::If(node) = stmt else { return None };
    if !node.elif_else_clauses.is_empty() {
        return None;
    }
    let key = key(&node.test, parameter)?;
    let [Stmt::ImportFrom(import), Stmt::Return(ret)] = node.body.as_slice() else {
        return None;
    };
    let [alias] = import.names.as_slice() else {
        return None;
    };
    let bound = alias.asname.as_ref().unwrap_or(&alias.name);
    let returned = ret.value.as_deref()?;
    let same = matches!(returned, Expr::Name(name) if name.id.as_str() == bound.as_str());
    let module = import.module.as_ref().map(|name| name.to_string());
    // `from . import app` can bind a submodule, so a branch names a module.
    if !same || alias.name.as_str() == "*" || module.is_none() {
        return None;
    }
    Some(Branch {
        key,
        level: import.level,
        module: module.unwrap_or_default(),
        name: alias.name.to_string(),
    })
}

/// The key of the test `parameter == "key"`.
fn key(test: &Expr, parameter: &str) -> Option<String> {
    let Expr::Compare(node) = test else {
        return None;
    };
    let ([CmpOp::Eq], [Expr::Name(left), Expr::StringLiteral(right)]) =
        (&*node.ops, &*node.operands)
    else {
        return None;
    };
    (left.id.as_str() == parameter).then(|| right.value.to_str().to_owned())
}

/// `raise AttributeError(...)` with the builtin class and arguments that are texts or plain
/// names: the call runs no code of the module.
fn raises_attribute_error(stmt: &Stmt, parameter: &str, free: &dyn Fn(&str) -> bool) -> bool {
    let Stmt::Raise(node) = stmt else {
        return false;
    };
    let Some(Expr::Call(call)) = node.exc.as_deref() else {
        return false;
    };
    let class = matches!(&*call.func, Expr::Name(name)
        if name.id.as_str() == "AttributeError" && free("AttributeError"));
    let plain = |expr: &Expr| match expr {
        Expr::Name(name) => plain_name(name.id.as_str(), parameter),
        Expr::StringLiteral(_) => true,
        Expr::FString(fstring) => fstring.value.iter().all(|part| match part {
            FStringPartRef::Literal(_) => true,
            FStringPartRef::FString(inner) => inner
                .elements
                .iter()
                .all(|element| field(element, parameter)),
        }),
        _ => false,
    };
    class
        && node.cause.is_none()
        && call.arguments.keywords.is_empty()
        && call.arguments.args.iter().all(plain)
}

/// A field of an f-string: the parameter or `__name__`, with a conversion (`!r`) but no format spec.
/// The conversion of a text runs no code of the module.
fn field(element: &InterpolatedStringElement, parameter: &str) -> bool {
    match element {
        InterpolatedStringElement::Literal(_) => true,
        InterpolatedStringElement::Interpolation(field) => {
            field.format_spec.is_none()
                && matches!(&*field.expression, Expr::Name(name)
                    if plain_name(name.id.as_str(), parameter))
        }
    }
}

fn plain_name(name: &str, parameter: &str) -> bool {
    name == parameter || name == "__name__"
}

#[cfg(test)]
#[path = "lazy_branch_tests.rs"]
mod tests;
