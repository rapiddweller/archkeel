// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The call of a name that makes an instance of a class of the scan (AD-566).
//!
//! An instance is no module object, so a use of it cannot change a module namespace. A call of a
//! name makes an instance of the class only when Python cannot run another constructor: the class
//! has no base and no keyword (its metaclass is `type`), its body binds no `__new__`, and each
//! decorator is `dataclasses.dataclass`. A store or a delete of `__new__` or `__class__`, a call of
//! `setattr` or `delattr`, or a use of `__setattr__` or `__delattr__` on anything but `object`
//! (`object.__setattr__` raises on a class) anywhere in the scan withholds the proof.

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, ExprContext};

use std::collections::{HashMap, HashSet};

use super::bound::Bound;
use super::bound_kind::Kind;
use super::uses_typing_guard::{stdlib_value, withheld};
use super::value::Deps;
use crate::module::Module;

/// The module and the symbol that an import names.
pub(super) type Origin<'m> = (&'m str, Option<&'m str>);

/// The facts that the visitor reads about the scan.
pub(super) struct Scan<'m> {
    pub(super) modules: HashSet<&'m str>,
    pub(super) bounds: HashMap<&'m str, Bound>,
    pub(super) hazardous: HashSet<&'m str>,
    pub(super) typing_values: HashSet<(String, String)>,
    /// A statement of the scan can change the class of a class or its `__new__` (AD-566).
    pub(super) class_patch: bool,
    /// A statement of the scan defines or stores `__or__` or `__ror__` (#2240): `A | B` can then
    /// give any object.
    pub(super) operator_hook: bool,
    /// The attribute names that a statement of the scan stores or deletes (#2240).
    pub(super) stored_attrs: HashSet<String>,
    /// A module of the scan names a copy hook, or is `copy` or `copyreg` (`copy_local.rs`).
    pub(super) copy_hook: bool,
    /// The imports of each module by bound name: (target module, symbol).
    pub(super) imports: HashMap<(&'m str, &'m str), Vec<Origin<'m>>>,
}

impl Scan<'_> {
    /// True when `name` is not a module, following plain re-exports.
    pub(super) fn callable(&self, module: &str, name: &str, depth: usize) -> bool {
        let Some(bound) = self.readable(module, name, depth) else {
            return false;
        };
        match bound.kind(name) {
            Some(Kind::Call) => {
                bound
                    .callee(name)
                    .is_some_and(|callee| self.constructs(module, callee, 0))
                    || self
                        .typing_values
                        .contains(&(module.to_owned(), name.to_owned()))
            }
            Some(Kind::Callable | Kind::Value) => true,
            // A name or a builtin call that reads only inert names (AD-530).
            Some(Kind::Derived) if self.typing_alias(module, name) => true,
            Some(Kind::Derived) => bound.deps(name).is_some_and(|deps| {
                deps.builtins.iter().all(|builtin| bound.unbound(builtin))
                    && deps.names.iter().all(|read| {
                        // A name that the module does not bind is a builtin or an error.
                        bound.unbound(read) || self.callable(module, read, depth + 1)
                    })
                    && self.type_form(module, bound, deps)
            }),
            Some(Kind::BuiltinGeneric(builtin)) => bound.unbound(builtin),
            Some(Kind::Other)
                if self
                    .typing_values
                    .contains(&(module.to_owned(), name.to_owned())) =>
            {
                true
            }
            Some(Kind::Import) => match self.imports.get(&(module, name)).map(Vec::as_slice) {
                // An object of a module outside the scan; code outside the scan hands in no
                // module of the scan (AD-530).
                Some([(target, _)]) if !self.modules.contains(target) => true,
                Some([(target, Some(symbol))]) => self.callable(target, symbol, depth + 1),
                _ => false,
            },
            _ => false,
        }
    }

    /// True when the type expression of a value holds no hook of the scan (#2240): `A | B` needs
    /// no `__or__` or `__ror__` in the scan, `base[...]` needs a builtin generic (a typing generic
    /// is judged by `typing_values`), and an attribute chain of a `TypeAlias` needs a root that is
    /// an import of a module outside the scan.
    fn type_form(&self, module: &str, bound: &Bound, deps: &Deps) -> bool {
        let subscripts = deps.factories.iter().all(|base| {
            bound.unbound(base)
                && matches!(
                    base.as_str(),
                    "list" | "dict" | "tuple" | "set" | "frozenset" | "type"
                )
        });
        let joins = !deps.operator || !self.operator_hook;
        let typed = deps.operator || !deps.factories.is_empty();
        let guarded = !typed || !self.class_patch;
        let roots = deps.external_roots.iter().all(|root| {
            bound.kind(root) == Some(Kind::Import)
                && matches!(
                    self.imports.get(&(module, root.as_str())).map(Vec::as_slice),
                    Some([(target, _)]) if !self.modules.contains(target)
                )
        });
        let unwritten = deps
            .external_attrs
            .iter()
            .all(|attr| !self.stored_attrs.contains(attr));
        subscripts && joins && guarded && roots && unwritten
    }

    /// True when `name` is a typing alias whose factory nothing replaces or hands on (AD-568).
    fn typing_alias(&self, module: &str, name: &str) -> bool {
        self.typing_values
            .contains(&(module.to_owned(), name.to_owned()))
    }

    /// The module and each module below it.
    pub(super) fn below(&self, module: &str) -> Vec<String> {
        let child = format!("{module}.");
        let names = self.modules.iter().copied();
        names
            .filter(|name| *name == module || name.starts_with(&child))
            .map(str::to_owned)
            .collect()
    }

    /// The bindings of `module` when the name `name` in it can be read as one plain binder.
    pub(super) fn readable(&self, module: &str, name: &str, depth: usize) -> Option<&Bound> {
        self.bounds.get(module).filter(|bound| {
            depth < 8
                && !bound.getattr
                && !bound.foreign_write
                && !(bound.copy_write && self.copy_hook)
                && !self.hazardous.contains(module)
                && !self.modules.contains(format!("{module}.{name}").as_str())
        })
    }

    /// True when a call of `name` makes an instance of a class of the scan (AD-566): the name is
    /// a class without base, keyword or `__new__`, and each decorator is `dataclasses.dataclass`.
    pub(super) fn constructs(&self, module: &str, name: &str, depth: usize) -> bool {
        let Some(bound) = self
            .readable(module, name, depth)
            .filter(|_| !self.class_patch)
        else {
            return false;
        };
        match bound.kind(name) {
            Some(Kind::Callable) => bound.based_class(name).is_some_and(|(bases, decorators)| {
                decorators.iter().all(|decorator| {
                    decorator
                        .as_deref()
                        .is_some_and(|d| self.dataclass(module, d))
                }) && bases
                    .iter()
                    .all(|base| self.plain_base(module, base, depth + 1))
            }),
            Some(Kind::Import) => match self.imports.get(&(module, name)).map(Vec::as_slice) {
                Some([(target, Some(symbol))]) if self.stdlib_value(target, symbol) => true,
                Some([(target, Some(symbol))]) => self.constructs(target, symbol, depth + 1),
                _ => false,
            },
            _ => false,
        }
    }

    /// True when the base `name` of a class of `module` adds no constructor: `object`, an import
    /// from outside the scan (the stated premise of AD-530), or a class of the scan that
    /// `constructs` itself (#2240).
    fn plain_base(&self, module: &str, name: &str, depth: usize) -> bool {
        let Some(bound) = self.bounds.get(module) else {
            return false;
        };
        if bound.unbound(name) {
            return name == "object";
        }
        match bound.kind(name) {
            Some(Kind::Import) => match self.imports.get(&(module, name)).map(Vec::as_slice) {
                Some([(target, _)]) if !self.modules.contains(target) => true,
                _ => self.constructs(module, name, depth),
            },
            Some(Kind::Callable) => self.constructs(module, name, depth),
            _ => false,
        }
    }

    /// True when `target.symbol` is a standard library name whose call gives a value (AD-568).
    fn stdlib_value(&self, target: &str, symbol: &str) -> bool {
        stdlib_value(target, symbol) && !self.modules.contains(target)
    }

    /// True when `name` in `module` is the one plain import of `dataclasses.dataclass`, and no
    /// module of the scan shadows `dataclasses`.
    fn dataclass(&self, module: &str, name: &str) -> bool {
        !self.modules.contains("dataclasses")
            && self.bounds.get(module).and_then(|bound| bound.kind(name)) == Some(Kind::Import)
            && matches!(
                self.imports.get(&(module, name)).map(Vec::as_slice),
                Some([("dataclasses", Some("dataclass"))])
            )
    }
}

/// A store or a delete of `__new__` or `__class__`, or a use of `__setattr__` or `__delattr__`
/// on anything but `object`: each can give a class another constructor or another metaclass.
struct PatchWatch(bool);

impl<'a> Visitor<'a> for PatchWatch {
    fn visit_expr(&mut self, expr: &'a Expr) {
        if let Expr::Attribute(node) = expr {
            let attr = node.attr.as_str();
            let on_object =
                matches!(&*node.value, Expr::Name(name) if name.id.as_str() == "object");
            self.0 |= (node.ctx != ExprContext::Load && matches!(attr, "__new__" | "__class__"))
                || (matches!(attr, "__setattr__" | "__delattr__") && !on_object);
        }
        visitor::walk_expr(self, expr);
    }
}

/// Any mention of `__or__` or `__ror__` in the scan: a name, an attribute, a binder of any form
/// (a tuple target, a loop target, `import ... as`, a parameter, an `except` or `match` name, a
/// `global` list), a keyword name, a text that holds the word (a dict key, `setattr`, `exec`), or a
/// three-argument `type(...)` that makes a class from a dict. One class rule: a union hook can be
/// bound in more forms than a list can name (#2240). CE and EE name neither word.
struct OperatorWatch(bool);

fn operator_name(name: &str) -> bool {
    name.contains("__or__") || name.contains("__ror__")
}

impl<'a> Visitor<'a> for OperatorWatch {
    fn visit_stmt(&mut self, stmt: &'a ruff_python_ast::Stmt) {
        use ruff_python_ast::Stmt;
        match stmt {
            Stmt::FunctionDef(node) => self.0 |= operator_name(node.name.as_str()),
            Stmt::ClassDef(node) => self.0 |= operator_name(node.name.as_str()),
            Stmt::Global(node) => self.0 |= node.names.iter().any(|n| operator_name(n.as_str())),
            Stmt::Nonlocal(node) => self.0 |= node.names.iter().any(|n| operator_name(n.as_str())),
            Stmt::Import(node) => self.alias_names(&node.names),
            Stmt::ImportFrom(node) => self.alias_names(&node.names),
            _ => {}
        }
        visitor::walk_stmt(self, stmt);
    }

    fn visit_parameter(&mut self, parameter: &'a ruff_python_ast::Parameter) {
        self.0 |= operator_name(parameter.name.as_str());
        visitor::walk_parameter(self, parameter);
    }

    fn visit_except_handler(&mut self, handler: &'a ruff_python_ast::ExceptHandler) {
        let ruff_python_ast::ExceptHandler::ExceptHandler(node) = handler;
        self.0 |= node
            .name
            .as_ref()
            .is_some_and(|n| operator_name(n.as_str()));
        visitor::walk_except_handler(self, handler);
    }

    fn visit_pattern(&mut self, pattern: &'a ruff_python_ast::Pattern) {
        use ruff_python_ast::Pattern;
        match pattern {
            Pattern::MatchAs(node) => {
                self.0 |= node
                    .name
                    .as_ref()
                    .is_some_and(|n| operator_name(n.as_str()));
            }
            Pattern::MatchStar(node) => {
                self.0 |= node
                    .name
                    .as_ref()
                    .is_some_and(|n| operator_name(n.as_str()));
            }
            Pattern::MatchMapping(node) => {
                self.0 |= node
                    .rest
                    .as_ref()
                    .is_some_and(|n| operator_name(n.as_str()));
            }
            _ => {}
        }
        visitor::walk_pattern(self, pattern);
    }

    fn visit_keyword(&mut self, keyword: &'a ruff_python_ast::Keyword) {
        self.0 |= keyword
            .arg
            .as_ref()
            .is_some_and(|n| operator_name(n.as_str()));
        visitor::walk_keyword(self, keyword);
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Name(node) => self.0 |= operator_name(node.id.as_str()),
            Expr::Attribute(node) => self.0 |= operator_name(node.attr.as_str()),
            Expr::StringLiteral(node) => self.0 |= operator_name(node.value.to_str()),
            Expr::BytesLiteral(node) => {
                let text: Vec<u8> = node.value.bytes().collect();
                self.0 |= text.windows(6).any(|w| w == b"__or__")
                    || text.windows(7).any(|w| w == b"__ror__");
            }
            Expr::Call(call) => {
                // `type("Name", bases, namespace)` builds a class from a dict.
                let three = call.arguments.args.len() == 3;
                self.0 |=
                    three && matches!(&*call.func, Expr::Name(name) if name.id.as_str() == "type");
            }
            _ => {}
        }
        visitor::walk_expr(self, expr);
    }
}

impl OperatorWatch {
    fn alias_names(&mut self, names: &[ruff_python_ast::Alias]) {
        for alias in names {
            self.0 |= operator_name(alias.name.as_str())
                || alias
                    .asname
                    .as_ref()
                    .is_some_and(|name| operator_name(name.as_str()));
        }
    }
}

/// The names of the attributes that a statement of the scan stores or deletes, also through
/// `setattr`, `delattr` or `object.__setattr__` with a text name (a computed name is the guard).
struct StoreWatch(HashSet<String>);

impl StoreWatch {
    /// The text name argument of `setattr(o, "name", v)`, `delattr` and `__setattr__`.
    fn call(&mut self, call: &ruff_python_ast::ExprCall) {
        let by_name =
            matches!(&*call.func, Expr::Name(n) if matches!(n.id.as_str(), "setattr" | "delattr"));
        let by_method = matches!(&*call.func, Expr::Attribute(a) if matches!(a.attr.as_str(), "__setattr__" | "__delattr__"));
        if let (true, Some(Expr::StringLiteral(text))) =
            (by_name || by_method, call.arguments.args.get(1))
        {
            self.0.insert(text.value.to_str().to_owned());
        }
    }
}

impl<'a> Visitor<'a> for StoreWatch {
    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Attribute(node) if node.ctx != ExprContext::Load => {
                self.0.insert(node.attr.to_string());
            }
            Expr::Call(call) => self.call(call),
            _ => {}
        }
        visitor::walk_expr(self, expr);
    }
}

/// The stored attribute names of the scan.
pub(super) fn stored_attrs(modules: &[Module]) -> HashSet<String> {
    let mut watch = StoreWatch(HashSet::new());
    modules
        .iter()
        .for_each(|module| watch.visit_body(&module.tree.body));
    watch.0
}

/// True when the scan mentions `__or__` or `__ror__` in any form (`OperatorWatch`).
pub(super) fn operator_hook(modules: &[Module]) -> bool {
    let mut watch = OperatorWatch(false);
    modules
        .iter()
        .for_each(|module| watch.visit_body(&module.tree.body));
    watch.0
}

/// True when a statement of the scan can give a class another constructor or metaclass.
pub(super) fn class_patch(scan: &Scan<'_>, modules: &[Module]) -> bool {
    scan.bounds.values().any(|bound| bound.attribute_write) || withheld(modules) || {
        let mut watch = PatchWatch(false);
        modules
            .iter()
            .for_each(|module| watch.visit_body(&module.tree.body));
        watch.0
    }
}
