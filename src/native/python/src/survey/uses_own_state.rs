// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The own state of a class (AD-2260 rules 6 and 10): which classes a write of `self.a = v` can
//! stay inside.
//!
//! An attribute write on the receiver of a method is a bounded write of the class when the write
//! can run no code of another module: the class and its base chain are bounded. A base is bounded
//! when it is absent, an unshadowed base with known stores, or a class of the
//! same module that is bounded itself. A metaclass or another class keyword, a class decorator, or
//! a `__setattr__` or `__delattr__` in the class makes the write run code that this walk does not
//! follow: the write stays a window. A base from another module stays a window too, also when the
//! scan reads that module (cross-module bases are not followed).

use ruff_python_ast::{Expr, Stmt, StmtClassDef, StmtFunctionDef};

use super::super::module_scopes::{constructed_class, unbound, Scope};
use super::proof::fixed_base;
use super::state::Uses;

impl Uses<'_, '_> {
    /// The class is bounded (`Ok`), or the first reason that its own state is not proven. See the
    /// module comment. `scope` is the scope of its body.
    pub(super) fn bounded_class(
        &self,
        node: &StmtClassDef,
        scope: &Scope,
    ) -> Result<(), &'static str> {
        let plain = node.bases().len() <= 1
            && node.keywords().is_empty()
            && node
                .bases()
                .iter()
                .all(|base| self.bounded_base(base, scope));
        if self.scopes.len() != 1 {
            return Err("the class is not defined at the module level");
        }
        if let Some(cause) = self
            .scan
            .unproven
            .cause(&self.module.name, node.name.as_str())
        {
            return Err(cause);
        }
        if !plain {
            return Err("the class has a base or a keyword that this scan cannot follow");
        }
        if !node.decorator_list.is_empty() {
            return Err("the class has a decorator");
        }
        if scope.defines("__setattr__") || scope.defines("__delattr__") {
            return Err("the class defines `__setattr__` or `__delattr__`");
        }
        Ok(())
    }

    fn bounded_base(&self, base: &Expr, scope: &Scope) -> bool {
        let Expr::Name(name) = base else {
            return false;
        };
        let name = name.id.as_str();
        if self.bounded_classes.contains(name) && self.binders.count(name) == Some(1) {
            return true;
        }
        fixed_base(name)
            && unbound(&self.scopes, name)
            && !scope.defines("__slots__")
            && !self.class_writes.can_write_matching(|field| {
                scope.defines(field)
                    || field.starts_with("__")
                    || (name != "object" && field == "args")
            })
    }

    /// A bounded class of the module level can be the base of a later class of the module.
    pub(super) fn remember_bounded(&mut self, node: &StmtClassDef, constructible: bool) {
        if self.scopes.len() == 1 {
            self.bounded_classes.insert(node.name.to_string());
            if constructible {
                self.constructible_classes.insert(node.name.to_string());
            }
        }
    }

    /// `Class(...)` of this bounded class returns an instance that only the body of the class (and
    /// of its constructible bases) shapes: no hook picks the instance, its class or its attribute
    /// stores, and no class attribute can be a descriptor of another module. The module must not
    /// store these hooks on any value either (`Class.__new__ = f`, `x.__class__ = C`).
    pub(super) fn constructible_class(&self, node: &StmtClassDef) -> bool {
        const HOOKS: [&str; 5] = [
            "__new__",
            "__class__",
            "__setattr__",
            "__delattr__",
            "__bases__",
        ];
        let bases = node.arguments.as_ref().is_none_or(|arguments| {
            arguments.args.iter().all(|base| match base {
                Expr::Name(name) => {
                    let name = name.id.as_str();
                    (self.constructible_classes.contains(name)
                        && self.binders.count(name) == Some(1))
                        || (name == "object" && unbound(&self.scopes, name))
                }
                _ => false,
            })
        });
        bases
            && !self.binders.accesses_namespace
            && !self.class_writes.opens_namespace()
            && !HOOKS.iter().any(|name| self.class_writes.can_write(name))
            && node.body.iter().all(|stmt| match stmt {
                Stmt::FunctionDef(method) => {
                    method.decorator_list.is_empty()
                        && method.name.as_str() != "__new__"
                        && inert_header(method)
                }
                Stmt::Assign(item) => item.value.is_literal_expr(),
                Stmt::AnnAssign(item) => {
                    item.value.as_deref().is_none_or(Expr::is_literal_expr)
                        && inert_annotation(Some(&item.annotation))
                }
                Stmt::Pass(_) => true,
                Stmt::Expr(item) => matches!(&*item.value, Expr::StringLiteral(_)),
                _ => false,
            })
    }

    /// `name` holds a fresh instance of a constructible class of this module (AD-3647): a write on
    /// it runs no code of another module.
    pub(super) fn fresh_instance(&self, name: &str) -> bool {
        constructed_class(&self.scopes, name).is_some_and(|class| {
            self.constructible_classes.contains(class) && self.binders.count(class) == Some(1)
        })
    }
}

/// A header runs in the class body when the class statement runs. A default or an annotation can
/// hold a walrus or a call that binds a class attribute from another module (AD-3647), so the
/// header holds no default and only names or texts as annotations.
fn inert_header(method: &StmtFunctionDef) -> bool {
    method.type_params.is_none()
        && inert_annotation(method.returns.as_deref())
        && method
            .parameters
            .iter()
            .all(|param| param.default().is_none() && inert_annotation(param.annotation()))
}

fn inert_annotation(annotation: Option<&Expr>) -> bool {
    annotation.is_none_or(|expr| {
        matches!(
            expr,
            Expr::Name(_) | Expr::StringLiteral(_) | Expr::NoneLiteral(_)
        )
    })
}
