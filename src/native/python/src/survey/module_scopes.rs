// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The scopes of a module for the uses of a module binding (#1506, AD-708).
//!
//! A load of a name reads the innermost function scope that binds it, then the enclosing ones,
//! then the module; a class body is a scope only for a load directly in it. A scope binds a name by
//! an import statement, or by anything else: a parameter, a store, a `del`, a `def` or `class`, an
//! `except` name, a match capture, a walrus (also inside a comprehension of the scope). `global`
//! and `nonlocal` move the name out of the function. A name that only imports bind is the module
//! of the import; one that only other bindings bind is another value; one that both bind may be
//! either. A comprehension binds its targets.

use std::collections::{HashMap, HashSet};

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Comprehension, ExceptHandler, Expr, Parameters, Pattern, Stmt};

use super::module_names::{nonlocal_names, parameter_names, private};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Module,
    Function,
    Class,
    Comprehension,
}

/// The names that one scope binds.
#[derive(Debug)]
pub(super) struct Scope {
    kind: Kind,
    imported: HashMap<String, Vec<String>>,
    other: HashSet<String>,
    assigned: HashSet<String>,
    local: HashSet<String>,
    parameters: HashSet<String>,
    object_bases: HashSet<String>,
    global: HashSet<String>,
    nonlocal: HashSet<String>,
    /// The first parameter of a function that no decorator wraps: the receiver of a method.
    receiver: Option<String>,
    /// The locals that only one `name = Class(...)` binds: a fresh instance, or no value.
    constructed: HashMap<String, String>,
    /// `None`: a class whose instances only run the code of this scan when an attribute is written;
    /// else the reason that its own state is not proven.
    unproven: Option<&'static str>,
}

/// What a name reads at a place.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Resolved {
    /// Only import statements bind it in its scope.
    Imported,
    /// Only other bindings bind it: it is no module object of an import.
    Value,
    /// Both bind it, or the order of a class body decides: it may be the module.
    Either,
    /// No scope binds it.
    Unbound,
}

impl Scope {
    /// The scope of a module, a function (with its parameters) or a class body.
    pub(super) fn of(kind: Kind, body: &[Stmt], parameters: Option<&Parameters>) -> Self {
        let mut binds = Binds::default();
        for stmt in body {
            binds.visit_stmt(stmt);
        }
        if kind == Kind::Function && !binds.built.is_empty() {
            binds.rebound = nonlocal_names(body);
        }
        if let Some(parameters) = parameters {
            let names: Vec<_> = parameter_names(parameters).collect();
            binds.other.extend(names.iter().cloned());
            binds.parameters.extend(names.iter().cloned());
            binds.local.extend(names);
        }
        binds.scope(kind)
    }

    /// The scope of a lambda: its parameters and its assignment expressions.
    pub(super) fn lambda(parameters: Option<&Parameters>, body: &Expr) -> Self {
        let mut binds = Binds::default();
        binds
            .other
            .extend(parameters.into_iter().flat_map(parameter_names));
        binds
            .local
            .extend(parameters.into_iter().flat_map(parameter_names));
        binds
            .parameters
            .extend(parameters.into_iter().flat_map(parameter_names));
        binds.visit_expr(body);
        binds.scope(Kind::Function)
    }

    /// The scope of a comprehension: its targets.
    pub(super) fn comprehension<'a>(
        generators: impl IntoIterator<Item = &'a Comprehension>,
    ) -> Self {
        let mut binds = Binds::default();
        for generator in generators {
            binds.visit_expr(&generator.target);
        }
        binds.scope(Kind::Comprehension)
    }

    fn decide(&self, name: &str) -> Resolved {
        match (self.imported.contains_key(name), self.other.contains(name)) {
            (true, false) => Resolved::Imported,
            (false, true) if self.kind == Kind::Class => Resolved::Either,
            (false, true) => Resolved::Value,
            _ => Resolved::Either,
        }
    }

    /// The body binds the name by a method, an assignment or an import: `__setattr__` is a hook.
    pub(super) fn defines(&self, name: &str) -> bool {
        self.other.contains(name) || self.imported.contains_key(name)
    }

    pub(super) fn set_bounded(&mut self, bounded: Result<(), &'static str>) {
        self.unproven = bounded.err();
    }

    fn binds(&self, name: &str) -> bool {
        self.imported.contains_key(name) || self.other.contains(name)
    }
}

/// Visit a definition's header in the current scope and return its body scope.
pub(super) fn definition<'a>(
    walk: &mut impl Visitor<'a>,
    stmt: &'a Stmt,
) -> Option<(Scope, &'a [Stmt])> {
    match stmt {
        Stmt::FunctionDef(node) => {
            for decorator in &node.decorator_list {
                walk.visit_decorator(decorator);
            }
            if let Some(params) = &node.type_params {
                walk.visit_type_params(params);
            }
            walk.visit_parameters(&node.parameters);
            if let Some(returns) = &node.returns {
                walk.visit_annotation(returns);
            }
            let mut scope = Scope::of(Kind::Function, &node.body, Some(&node.parameters));
            if node.decorator_list.is_empty() {
                let first = node
                    .parameters
                    .posonlyargs
                    .first()
                    .or(node.parameters.args.first());
                scope.receiver = first.map(|first| first.parameter.name.to_string());
            }
            Some((scope, &node.body))
        }
        Stmt::ClassDef(node) => {
            for decorator in &node.decorator_list {
                walk.visit_decorator(decorator);
            }
            if let Some(params) = &node.type_params {
                walk.visit_type_params(params);
            }
            if let Some(arguments) = &node.arguments {
                walk.visit_arguments(arguments);
            }
            let scope = Scope::of(Kind::Class, &node.body, None);
            Some((scope, &node.body))
        }
        _ => None,
    }
}

/// What `name` reads in the innermost scope of `stack`; `stack[0]` is the module.
pub(super) fn resolve(stack: &[Scope], name: &str) -> Resolved {
    owner(stack, name).map_or(Resolved::Unbound, |at| stack[at].decide(name))
}

pub(super) fn unbounded_receiver(stack: &[Scope], name: &str) -> bool {
    if stack
        .last()
        .is_some_and(|scope| scope.global.contains(name) || scope.nonlocal.contains(name))
    {
        return true;
    }
    owner(stack, name).is_none_or(|at| {
        let scope = &stack[at];
        !scope.local.contains(name)
            || scope.assigned.contains(name)
            || scope.parameters.contains(name)
            || scope.imported.contains_key(name)
            || scope.imported.contains_key("*")
            || (scope.object_bases.contains(name) && !unbound(&stack[..=at], "object"))
    })
}

/// `name` is the receiver of the method that holds the place, in a bounded class: an attribute
/// write on it is the own state of the class, not a window. The method is defined directly in the
/// class body, has no decorator, and never rebinds the receiver (`global` or `nonlocal` of a
/// parameter is a syntax error, so it needs no check).
pub(super) fn own_state_receiver(stack: &[Scope], name: &str) -> bool {
    let [.., class, method] = stack else {
        return false;
    };
    class.kind == Kind::Class
        && class.unproven.is_none()
        && method.kind == Kind::Function
        && method.receiver.as_deref() == Some(name)
        && !method.assigned.contains(name)
        && !method.imported.contains_key(name)
        && !method.imported.contains_key("*")
}

/// The class that `name` is a fresh instance of: the innermost scope is a function and only one
/// `name = Class(...)` binds `name` (AD-3647). No inner scope binds the class name. The caller
/// decides if the class is constructible.
pub(super) fn constructed_class<'a>(stack: &'a [Scope], name: &str) -> Option<&'a str> {
    let [_, .., function] = stack else {
        return None;
    };
    let class = function.constructed.get(name)?;
    (!stack[1..].iter().any(|scope| scope.binds(class))).then_some(class.as_str())
}

/// The reason that a write on `name` is no own state, when `name` is the receiver of a method of a class
/// whose own state is not proven.
pub(super) fn own_state_cause(stack: &[Scope], name: &str) -> Option<&'static str> {
    let [.., class, method] = stack else {
        return None;
    };
    let receiver = class.kind == Kind::Class
        && method.kind == Kind::Function
        && method.receiver.as_deref() == Some(name)
        && !method.assigned.contains(name);
    receiver.then_some(class.unproven).flatten()
}

/// A name bound only by written imports of this origin in its lexical scope.
pub(super) fn imports(stack: &[Scope], name: &str, origin: &str) -> bool {
    let Some(at) = owner(stack, name) else {
        return false;
    };
    let scope = &stack[at];
    !scope.imported.contains_key("*")
        && scope.decide(name) == Resolved::Imported
        && scope.imported.get(name).is_some_and(|origins| {
            !origins.is_empty() && origins.iter().all(|found| found == origin)
        })
}

/// A star import can replace an otherwise unbound builtin name.
pub(super) fn unbound(stack: &[Scope], name: &str) -> bool {
    resolve(stack, name) == Resolved::Unbound
        && stack.iter().all(|scope| !scope.imported.contains_key("*"))
}

fn owner(stack: &[Scope], name: &str) -> Option<usize> {
    let innermost = stack.len().saturating_sub(1);
    for (at, scope) in stack.iter().enumerate().rev() {
        if scope.kind == Kind::Class && at != innermost {
            continue;
        }
        if scope.global.contains(name) {
            return Some(0);
        }
        if scope.nonlocal.contains(name) {
            continue;
        }
        if scope.binds(name) {
            return Some(at);
        }
    }
    None
}

/// The names that the statements of one scope bind; a nested scope is not read.
#[derive(Default)]
struct Binds {
    imported: HashMap<String, Vec<String>>,
    other: HashSet<String>,
    assigned: HashSet<String>,
    local: HashSet<String>,
    parameters: HashSet<String>,
    object_bases: HashSet<String>,
    global: HashSet<String>,
    nonlocal: HashSet<String>,
    /// How often a non-import form binds each name.
    stores: HashMap<String, usize>,
    built: HashMap<String, String>,
    /// The names that a nested function names in `nonlocal`.
    rebound: HashSet<String>,
}

impl Binds {
    fn bind(&mut self, name: &str) {
        self.other.insert(name.to_owned());
        self.assigned.insert(name.to_owned());
        *self.stores.entry(name.to_owned()).or_default() += 1;
    }

    fn scope(self, kind: Kind) -> Scope {
        // One private spelling in the scope can name any other local of it.
        let spelled = (self.stores.keys().chain(&self.global).chain(&self.nonlocal)).chain(
            self.imported
                .keys()
                .chain(&self.rebound)
                .chain(&self.parameters),
        );
        let mangled = spelled.into_iter().any(|name| private(name));
        let constructed = self
            .built
            .into_iter()
            .filter(|(name, class)| {
                kind == Kind::Function
                    && !mangled
                    && !private(class)
                    && self.stores.get(name) == Some(&1)
                    && !self.imported.contains_key(name)
                    && !self.parameters.contains(name)
                    && !self.global.contains(name)
                    && !self.nonlocal.contains(name)
                    && !self.rebound.contains(name)
            })
            .collect();
        Scope {
            constructed,
            kind,
            imported: self.imported,
            other: self.other,
            assigned: self.assigned,
            local: self.local,
            parameters: self.parameters,
            object_bases: self.object_bases,
            global: self.global,
            nonlocal: self.nonlocal,
            receiver: None,
            unproven: Some("the scope is no class"),
        }
    }
}

impl<'a> Visitor<'a> for Binds {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        match stmt {
            Stmt::FunctionDef(node) => {
                self.other.insert(node.name.to_string());
                *self.stores.entry(node.name.to_string()).or_default() += 1;
                if !self.local.insert(node.name.to_string()) || !node.decorator_list.is_empty() {
                    self.assigned.insert(node.name.to_string());
                }
                for decorator in &node.decorator_list {
                    self.visit_decorator(decorator);
                }
                if let Some(params) = &node.type_params {
                    self.visit_type_params(params);
                }
                self.visit_parameters(&node.parameters);
                if let Some(returns) = &node.returns {
                    self.visit_annotation(returns);
                }
            }
            Stmt::ClassDef(node) => {
                self.other.insert(node.name.to_string());
                *self.stores.entry(node.name.to_string()).or_default() += 1;
                if node.arguments.as_ref().is_some_and(|arguments| {
                    matches!(arguments.args.as_slice(), [Expr::Name(name)] if name.id.as_str() == "object")
                }) {
                    self.object_bases.insert(node.name.to_string());
                }
                let plain_bases = node.arguments.as_ref().is_none_or(|arguments| {
                    arguments.keywords.is_empty()
                        && (arguments.args.is_empty()
                            || matches!(arguments.args.as_slice(), [Expr::Name(name)] if name.id.as_str() == "object"))
                });
                if !self.local.insert(node.name.to_string())
                    || !node.decorator_list.is_empty()
                    || !plain_bases
                {
                    self.assigned.insert(node.name.to_string());
                }
                for decorator in &node.decorator_list {
                    self.visit_decorator(decorator);
                }
                if let Some(params) = &node.type_params {
                    self.visit_type_params(params);
                }
                if let Some(arguments) = &node.arguments {
                    self.visit_arguments(arguments);
                }
            }
            Stmt::Import(node) => {
                for alias in &node.names {
                    let full = alias.name.as_str();
                    let first = full.split('.').next().unwrap_or(full);
                    let (name, origin) = alias
                        .asname
                        .as_ref()
                        .map_or((first, first), |name| (name.as_str(), full));
                    self.imported
                        .entry(name.to_owned())
                        .or_default()
                        .push(origin.to_owned());
                }
            }
            Stmt::ImportFrom(node) => {
                let module = node.module.as_ref().filter(|_| node.level == 0);
                for alias in &node.names {
                    let name = alias.asname.as_ref().unwrap_or(&alias.name);
                    let origins = self.imported.entry(name.to_string()).or_default();
                    origins.extend(
                        module.map(|module| format!("{}.{}", module.as_str(), alias.name.as_str())),
                    );
                }
            }
            Stmt::Assign(node) => {
                let class = node
                    .value
                    .as_call_expr()
                    .and_then(|call| call.func.as_name_expr());
                if let ([Expr::Name(target)], Some(class)) = (node.targets.as_slice(), class) {
                    self.built
                        .insert(target.id.to_string(), class.id.to_string());
                }
                visitor::walk_stmt(self, stmt);
            }
            Stmt::Global(node) => self
                .global
                .extend(node.names.iter().map(ToString::to_string)),
            Stmt::Nonlocal(node) => {
                self.nonlocal
                    .extend(node.names.iter().map(ToString::to_string));
            }
            _ => visitor::walk_stmt(self, stmt),
        }
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Name(node) if !node.ctx.is_load() => self.bind(node.id.as_str()),
            Expr::Lambda(node) => {
                if let Some(parameters) = &node.parameters {
                    self.visit_parameters(parameters);
                }
            }
            // A comprehension binds its targets; a walrus in it binds in this scope.
            Expr::ListComp(_) | Expr::SetComp(_) | Expr::DictComp(_) | Expr::Generator(_) => {
                Walrus(self).visit_expr(expr);
            }
            _ => visitor::walk_expr(self, expr),
        }
    }

    fn visit_except_handler(&mut self, handler: &'a ExceptHandler) {
        let ExceptHandler::ExceptHandler(node) = handler;
        if let Some(name) = &node.name {
            self.bind(name.as_str());
        }
        visitor::walk_except_handler(self, handler);
    }

    fn visit_pattern(&mut self, pattern: &'a Pattern) {
        let name = match pattern {
            Pattern::MatchAs(node) => node.name.as_ref(),
            Pattern::MatchStar(node) => node.name.as_ref(),
            Pattern::MatchMapping(node) => node.rest.as_ref(),
            _ => None,
        };
        if let Some(name) = name {
            self.bind(name.as_str());
        }
        visitor::walk_pattern(self, pattern);
    }
}

/// The walrus targets of a comprehension, which bind in the enclosing scope.
struct Walrus<'s>(&'s mut Binds);

impl<'a> Visitor<'a> for Walrus<'_> {
    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Lambda(node) => {
                if let Some(parameters) = &node.parameters {
                    self.visit_parameters(parameters);
                }
            }
            Expr::Named(node) => {
                if let Expr::Name(target) = &*node.target {
                    self.0.bind(target.id.as_str());
                }
                self.visit_expr(&node.value);
            }
            _ => visitor::walk_expr(self, expr),
        }
    }
}
