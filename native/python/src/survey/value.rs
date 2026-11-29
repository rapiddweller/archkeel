// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! What the value of a module-level assignment reads, when it can hold no module (AD-530).
//!
//! A name of a package that another module imports and uses as a value escapes the package
//! (`uses.rs`), because the value might be a module of the scan. A value that is built only from
//! constants, from the builtin constructors `tuple`, `list`, `set`, `frozenset`, `dict`, `sorted`
//! and the scalar builtins, from names, and from `.keys()`, `.values()` and `.items()` of such a
//! value, holds a module only if one of its names does. `Deps` lists those names and builtins;
//! `uses.rs` decides each of them. Any other form (a call, an attribute, a subscript, an
//! operator, a comprehension, a starred item) is no value of this kind.

use crate::module::builtin_roles::{self, Role};
use ruff_python_ast::{Expr, ExprCall, Operator, Stmt};

/// The names and the builtins that a value reads.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct Deps {
    /// Names of the module scope: each must be inert for the value to be inert.
    pub names: Vec<String>,
    /// Builtin functions that the value calls: the module must not bind them.
    pub builtins: Vec<&'static str>,
    /// The value joins types with `|`: no class of the scan may define `__or__` or `__ror__` (#2240).
    pub operator: bool,
    /// The names that the value subscripts: each must be a builtin generic or a typing generic.
    pub factories: Vec<String>,
    /// The root names of an attribute chain that a `TypeAlias` declares: each must be an import
    /// of a module outside the scan.
    pub external_roots: Vec<String>,
    /// The attribute names of that chain: the scan must store to none of them.
    pub external_attrs: Vec<String>,
}

/// What `value` reads, or `None` when it can hold a module that it does not name.
pub(super) fn value_deps(value: &Expr) -> Option<Deps> {
    let mut deps = Deps::default();
    read(value, &mut deps).then_some(deps)
}

fn read(value: &Expr, deps: &mut Deps) -> bool {
    match value {
        Expr::StringLiteral(_)
        | Expr::BytesLiteral(_)
        | Expr::NumberLiteral(_)
        | Expr::BooleanLiteral(_)
        | Expr::NoneLiteral(_)
        | Expr::EllipsisLiteral(_)
        | Expr::FString(_)
        | Expr::Lambda(_) => true,
        Expr::Name(name) => {
            deps.names.push(name.id.to_string());
            true
        }
        Expr::Tuple(node) => node.elts.iter().all(|item| read(item, deps)),
        Expr::List(node) => node.elts.iter().all(|item| read(item, deps)),
        Expr::Set(node) => node.elts.iter().all(|item| read(item, deps)),
        Expr::Dict(node) => node.items.iter().all(|item| {
            // `{**other}` has no key: the value is no plain display.
            item.key.as_ref().is_some_and(|key| read(key, deps)) && read(&item.value, deps)
        }),
        Expr::Call(call) => call_value(call, deps),
        // A type expression (#2240): `A | B` and `generic[...]`. The slice holds names, constants,
        // lists and tuples of them, and nested type expressions; no call.
        Expr::BinOp(node) if node.op == Operator::BitOr => {
            deps.operator = true;
            read(&node.left, deps) && read(&node.right, deps)
        }
        Expr::Subscript(node) => {
            let Expr::Name(base) = &*node.value else {
                return false;
            };
            deps.factories.push(base.id.to_string());
            slice(&node.slice, deps)
        }
        _ => false,
    }
}

fn slice(value: &Expr, deps: &mut Deps) -> bool {
    match value {
        Expr::Tuple(node) => node.elts.iter().all(|item| slice(item, deps)),
        Expr::List(node) => node.elts.iter().all(|item| slice(item, deps)),
        Expr::Call(_) | Expr::Lambda(_) | Expr::Dict(_) | Expr::Set(_) => false,
        other => read(other, deps),
    }
}

/// The root name and the attribute names of a chain `a.b` or `a.b.c` of attribute loads.
pub(super) fn attribute_chain(value: &Expr) -> Option<(String, Vec<String>)> {
    let Expr::Attribute(outer) = value else {
        return None;
    };
    match &*outer.value {
        Expr::Name(name) => Some((name.id.to_string(), vec![outer.attr.to_string()])),
        Expr::Attribute(inner) => match &*inner.value {
            Expr::Name(name) => Some((
                name.id.to_string(),
                vec![inner.attr.to_string(), outer.attr.to_string()],
            )),
            _ => None,
        },
        _ => None,
    }
}

/// A call of a builtin constructor, or `.keys()`, `.values()` and `.items()` of a value.
fn call_value(call: &ExprCall, deps: &mut Deps) -> bool {
    let args = &call.arguments;
    match &*call.func {
        Expr::Name(name) => {
            let id = name.id.as_str();
            if let Some(scalar) =
                builtin_roles::named(Role::SCALAR_CALL).find(|candidate| *candidate == id)
            {
                deps.builtins.push(scalar);
                return true;
            }
            let Some(container) =
                builtin_roles::named(Role::CONTAINER_CALL).find(|candidate| *candidate == id)
            else {
                return false;
            };
            deps.builtins.push(container);
            let plain = args.keywords.iter().all(|keyword| keyword.arg.is_some());
            plain
                && args.args.iter().all(|item| read(item, deps))
                && args
                    .keywords
                    .iter()
                    .all(|keyword| read(&keyword.value, deps))
        }
        Expr::Attribute(node) => {
            let view = matches!(node.attr.as_str(), "keys" | "values" | "items");
            view && args.is_empty() && read(&node.value, deps)
        }
        _ => false,
    }
}

/// The targets and the value of a plain or annotated assignment; `None` for any other statement.
pub(super) fn assignment_parts(stmt: &Stmt) -> Option<(Vec<&Expr>, Option<&Expr>)> {
    match stmt {
        Stmt::Assign(node) => Some((node.targets.iter().collect(), Some(&node.value))),
        Stmt::AnnAssign(node) => Some((vec![&*node.target], node.value.as_deref())),
        _ => None,
    }
}
