// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The own state of a class (AD-2260 rules 6 and 10): which classes a write of `self.a = v` can
//! stay inside.
//!
//! An attribute write on the receiver of a method is a bounded write of the class when the write
//! can run no code of another module: the class and its base chain are bounded. A base is bounded
//! when it is absent, `object`, a builtin name that no import or binding shadows, or a class of the
//! same module that is bounded itself. A metaclass or another class keyword, a class decorator, or
//! a `__setattr__` or `__delattr__` in the class makes the write run code that this walk does not
//! follow: the write stays a window. A base from another module stays a window too, also when the
//! scan reads that module (cross-module bases are not followed).

use ruff_python_ast::{Expr, StmtClassDef};

use super::super::module_scopes::{unbound, Scope};
use super::visit::Uses;

impl Uses<'_, '_> {
    /// The class is bounded (`Ok`), or the first reason that its own state is not proven. See the
    /// module comment. `scope` is the scope of its body.
    pub(super) fn bounded_class(
        &self,
        node: &StmtClassDef,
        scope: &Scope,
    ) -> Result<(), &'static str> {
        let plain = node.arguments.as_ref().is_none_or(|arguments| {
            arguments.keywords.is_empty()
                && arguments.args.iter().all(|base| self.bounded_base(base))
        });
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

    fn bounded_base(&self, base: &Expr) -> bool {
        let Expr::Name(name) = base else {
            return false;
        };
        let name = name.id.as_str();
        (self.bounded_classes.contains(name) && self.binders.count(name) == Some(1))
            || unbound(&self.scopes, name)
    }

    /// A bounded class of the module level can be the base of a later class of the module.
    pub(super) fn remember_bounded(&mut self, node: &StmtClassDef) {
        if self.scopes.len() == 1 {
            self.bounded_classes.insert(node.name.to_string());
        }
    }
}
