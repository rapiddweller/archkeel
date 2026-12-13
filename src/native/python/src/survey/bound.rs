// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The names that a module body may bind, at any depth (AD-504): the one function that both the
//! package shadow rule (`package_body.rs`) and the proof of a re-export (`routes.rs`) read.
//!
//! Python binds a module attribute by a statement of the module scope in any compound statement
//! (`if`, `try`, `for`, `with`, `match`), by each target form, by a walrus, by `del`, and by a
//! function that declares the name `global`. A name has one *plain* binder when exactly one
//! statement binds it and that statement is a `def`, `class`, `import` or `name = value` directly
//! in the module body. Any other binding makes the name ambiguous: the survey cannot say what the
//! attribute is when the module runs. A star import binds names that the survey cannot list.

use std::collections::{HashMap, HashSet};

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{
    ExceptHandler, Expr, ExprContext, Parameter, Pattern, Stmt, StmtFunctionDef, StmtImportFrom,
};
use ruff_text_size::{Ranged, TextRange, TextSize};

use super::binders::{
    bind_handler, bind_handler_and_pattern, bind_pattern, declared, import_bindings, Bind,
};
use super::bound_kind::{value_kind, Kind};
use crate::module::plain_name;

const OVERLOAD: &str = "overload";

/// One statement that binds a name at module scope.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Site {
    /// The statement is directly in the module body: no `if`, `try`, `for`, `with` or `match`.
    plain: bool,
    start: TextSize,
    kind: Kind,
}

/// The module-scope binders of one module body.
#[derive(Default)]
pub(super) struct Bound {
    sites: HashMap<String, Vec<Site>>,
    /// Names that a function of the module declares `global` (a write binds the module name).
    globals: HashSet<String>,
    /// An attribute write can replace the decorator without rebinding the module.
    overload_writes: HashSet<String>,
    /// A star import binds names that cannot be listed.
    pub(super) opaque: bool,
    /// A top-level `__getattr__` can give any attribute.
    pub(super) getattr: bool,
    /// A namespace write through a runtime attribute helper can change a binding.
    pub(super) attribute_write: bool,
    /// Attribute writes that can change a module of the scan.
    pub(super) foreign_writes: Vec<TextRange>,
}

impl Bound {
    pub(super) fn of(body: &[Stmt]) -> Self {
        let mut walk = Walk::default();
        walk.visit_body(body);
        walk.bound
    }

    /// The end of a sole direct binding to a callable that is not a loader.
    pub(super) fn local_callable_end(&self, body: &[Stmt], name: &str) -> Option<TextSize> {
        body.iter().find_map(|stmt| {
            let range = stmt.range();
            if !self.sole(name, range.start()) {
                return None;
            }
            let ordinary = match stmt {
                Stmt::FunctionDef(node) => node.decorator_list.is_empty(),
                Stmt::Assign(node) => match node.value.as_ref() {
                    Expr::Lambda(_) => true,
                    Expr::Name(value) => value.id.as_str() == "print" && self.unbound("print"),
                    _ => false,
                },
                _ => false,
            };
            ordinary.then(|| range.end())
        })
    }

    /// True when `start` is the one statement that binds `name`, it is a plain statement of the
    /// module body, and nothing else can bind the name.
    pub(super) fn sole(&self, name: &str, start: TextSize) -> bool {
        !self.opaque
            && !self.globals.contains(name)
            && self.sites.get(name).is_some_and(
                |sites| matches!(sites.as_slice(), [only] if only.plain && only.start == start),
            )
    }

    /// What the one plain statement that binds `name` makes it, or `None` when the name has no
    /// sole plain binder.
    pub(super) fn kind(&self, name: &str) -> Option<Kind> {
        let sites = self
            .sites
            .get(name)
            .filter(|_| !self.opaque && !self.globals.contains(name))?;
        match sites.as_slice() {
            [only] if only.plain => Some(only.kind),
            _ => None,
        }
    }

    /// The written binding of each standard overload group, without a signature proof.
    pub(super) fn overloads<'a>(&self, body: &'a [Stmt]) -> HashMap<&'a str, bool> {
        let decorators = self.overload_imports(body);
        if decorators.is_empty() {
            return HashMap::new();
        }

        let signature = |node: &StmtFunctionDef| {
            let Some(decorator) = node.decorator_list.first() else {
                return false;
            };
            let name = match &decorator.expression {
                Expr::Name(name) => Some((name.id.as_str(), false)),
                Expr::Attribute(attr) if attr.attr.as_str() == OVERLOAD => {
                    plain_name(&attr.value).map(|name| (name, true))
                }
                _ => None,
            };
            name.and_then(|key| decorators.get(&key))
                .is_some_and(|start| *start < decorator.range().start())
        };

        body.chunk_by(|left, right| {
            matches!((left, right), (Stmt::FunctionDef(left), Stmt::FunctionDef(right))
                if left.name.as_str() == right.name.as_str())
        })
        .filter_map(|group| {
            let (Stmt::FunctionDef(last), declarations) = group.split_last()? else {
                return None;
            };
            let name = last.name.as_str();
            if signature(last) {
                return Some((name, false));
            }
            let complete = !declarations.is_empty()
                && last.decorator_list.is_empty()
                && !self.globals.contains(name)
                && self
                    .sites
                    .get(name)
                    .is_some_and(|sites| sites.len() == group.len())
                && declarations
                    .iter()
                    .all(|stmt| matches!(stmt, Stmt::FunctionDef(node) if node.decorator_list.len() == 1 && signature(node)));
            complete.then_some((name, true))
        })
        .collect()
    }

    /// The sole direct imports that identify the standard decorator before its use.
    fn overload_imports<'a>(&self, body: &'a [Stmt]) -> HashMap<(&'a str, bool), TextSize> {
        let mut found = HashMap::new();
        for stmt in body {
            let (aliases, imported, qualified) = match stmt {
                Stmt::Import(node) => (&node.names, "typing", true),
                Stmt::ImportFrom(node)
                    if node.level == 0
                        && node
                            .module
                            .as_ref()
                            .is_some_and(|name| name.as_str() == "typing") =>
                {
                    (&node.names, OVERLOAD, false)
                }
                _ => continue,
            };
            let start = stmt.range().start();
            let names = aliases
                .iter()
                .filter(|alias| alias.name.as_str() == imported)
                .map(|alias| alias.asname.as_ref().unwrap_or(&alias.name).as_str());
            if qualified
                && names
                    .clone()
                    .any(|name| self.overload_writes.contains(name))
            {
                return HashMap::new();
            }
            found.extend(
                names
                    .filter(|name| self.sole(name, start))
                    .map(|name| ((name, qualified), start)),
            );
        }
        found
    }

    /// Each name that a statement of the module scope, or a `global` declaration, binds.
    pub(super) fn names(&self) -> HashSet<String> {
        let sites = self.sites.keys().cloned();
        sites.chain(self.globals.iter().cloned()).collect()
    }

    pub(super) fn unbound(&self, name: &str) -> bool {
        !self.opaque && !self.globals.contains(name) && !self.sites.contains_key(name)
    }

    /// The names that only the statement at `start` binds (`from . import name`, AD-53).
    pub(super) fn only_at(&self, name: &str, start: TextSize) -> bool {
        self.sites
            .get(name)
            .is_some_and(|sites| matches!(sites.as_slice(), [only] if only.start == start))
            && !self.globals.contains(name)
    }
}

/// The statements of the module body that bind each name of a plain `from . import name`.
pub(super) fn plain_from(node: &StmtImportFrom) -> impl Iterator<Item = (&str, TextSize)> {
    let start = node.range().start();
    node.names
        .iter()
        .filter(|alias| alias.asname.is_none())
        .map(move |alias| (alias.name.as_str(), start))
}

#[derive(Default)]
struct Walk {
    bound: Bound,
    /// The depth of function and class definitions: only depth 0 binds a module name.
    scope: usize,
    /// The depth of compound statements at module scope.
    depth: usize,
}

impl Walk {
    fn site(&mut self, name: &str, start: TextSize, plain: bool, kind: Kind) {
        if self.scope == 0 {
            if name == "__getattr__" {
                // Any binder of `__getattr__` opens the package: every name of it is ambiguous.
                self.bound.getattr = true;
            }
            let plain = plain && self.depth == 0;
            let site = Site { plain, start, kind };
            self.bound
                .sites
                .entry(name.to_owned())
                .or_default()
                .push(site);
        }
    }

    /// A star import of the module scope binds names that cannot be listed.
    fn star(&mut self, stmt: &Stmt) {
        let Stmt::ImportFrom(node) = stmt else {
            return;
        };
        let star = node.names.iter().any(|alias| alias.name.as_str() == "*");
        self.bound.opaque |= star && self.scope == 0;
    }

    /// The body of a definition: the names of its statements bind in a scope of their own.
    fn body_scope<'a>(&mut self, body: &'a [Stmt])
    where
        Self: Visitor<'a>,
    {
        self.scope += 1;
        self.visit_body(body);
        self.scope -= 1;
    }

    fn definition(&mut self, name: &str, start: TextSize) {
        self.site(name, start, true, Kind::Callable);
    }

    fn assignment_target<'a>(&mut self, target: &'a Expr, start: TextSize, value: Option<&Expr>)
    where
        Self: Visitor<'a>,
    {
        let kind = value.map_or(Kind::Other, |value| value_kind(value).0);
        match target {
            Expr::Name(name) => {
                self.site(name.id.as_str(), start, true, kind);
            }
            other => self.visit_expr(other),
        }
    }
}

impl<'a> Visitor<'a> for Walk {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        let start = stmt.range().start();
        match stmt {
            Stmt::FunctionDef(node) => {
                self.definition(node.name.as_str(), start);
                // The decorators, the defaults, the annotations run in the enclosing scope.
                node.decorator_list
                    .iter()
                    .for_each(|item| self.visit_decorator(item));
                self.visit_parameters(&node.parameters);
                node.returns.iter().for_each(|item| self.visit_expr(item));
                self.body_scope(&node.body);
            }
            Stmt::ClassDef(node) => {
                self.definition(node.name.as_str(), start);
                // The decorators, the base classes and the keywords run in the enclosing scope.
                node.decorator_list
                    .iter()
                    .for_each(|item| self.visit_decorator(item));
                node.arguments
                    .iter()
                    .for_each(|item| self.visit_arguments(item));
                self.body_scope(&node.body);
            }
            Stmt::Import(_) | Stmt::ImportFrom(_) => {
                self.star(stmt);
                for name in import_bindings(stmt) {
                    self.site(&name, start, true, Kind::Import);
                }
            }
            Stmt::Global(_) | Stmt::Nonlocal(_) => {
                let names = declared(stmt).iter().map(|name| name.to_string());
                self.bound.globals.extend(names);
                self.bound.getattr |= self.bound.globals.contains("__getattr__");
            }
            Stmt::TypeAlias(node) => {
                if let Expr::Name(name) = &*node.name {
                    self.site(name.id.as_str(), start, true, Kind::Value);
                }
                if let Some(params) = &node.type_params {
                    self.visit_type_params(params);
                }
                self.visit_expr(&node.value);
            }
            Stmt::Assign(node) => {
                for target in &node.targets {
                    self.assignment_target(target, start, Some(&node.value));
                }
                self.visit_expr(&node.value);
            }
            Stmt::AnnAssign(node) => {
                self.assignment_target(&node.target, start, node.value.as_deref());
                self.visit_expr(&node.annotation);
                node.value.iter().for_each(|value| self.visit_expr(value));
            }
            Stmt::If(_)
            | Stmt::For(_)
            | Stmt::While(_)
            | Stmt::With(_)
            | Stmt::Try(_)
            | Stmt::Match(_) => {
                self.depth += 1;
                visitor::walk_stmt(self, stmt);
                self.depth -= 1;
            }
            _ => visitor::walk_stmt(self, stmt),
        }
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        if let Some(receiver) = overload_write(expr) {
            self.bound.overload_writes.insert(receiver.to_owned());
        }
        if let Expr::Call(call) = expr {
            let name = match &*call.func {
                Expr::Name(name) => Some(name.id.as_str()),
                Expr::Attribute(attr) => Some(attr.attr.as_str()),
                _ => None,
            };
            let helper = matches!(name, Some("setattr" | "delattr"));
            self.bound.attribute_write |= helper;
            if helper {
                self.bound.foreign_writes.push(expr.range());
            }
        }
        if let Expr::Name(node) = expr {
            if matches!(node.ctx, ExprContext::Store | ExprContext::Del) {
                self.site(node.id.as_str(), expr.range().start(), false, Kind::Other);
            }
        }
        visitor::walk_expr(self, expr);
    }

    fn visit_parameter(&mut self, parameter: &'a Parameter) {
        // The name of a parameter binds in the body, not in the module; its annotation runs here.
        parameter
            .annotation
            .iter()
            .for_each(|item| self.visit_expr(item));
    }

    bind_handler_and_pattern!();
}

fn overload_write(expr: &Expr) -> Option<&str> {
    match expr {
        Expr::Attribute(attr)
            if attr.ctx != ExprContext::Load && attr.attr.as_str() == OVERLOAD =>
        {
            plain_name(&attr.value)
        }
        Expr::Call(call) if super::class_writes::writer(&call.func) => {
            let [receiver, name, ..] = call.arguments.args.as_ref() else {
                return None;
            };
            if matches!(name, Expr::StringLiteral(text) if text.value.to_str() != OVERLOAD) {
                return None;
            }
            plain_name(receiver)
        }
        _ => None,
    }
}

impl<'a> Bind<'a> for Walk {
    fn bind_name(&mut self, name: &'a str) {
        self.site(name, TextSize::default(), false, Kind::Other);
    }
}

#[cfg(test)]
#[path = "bound_tests.rs"]
mod tests;
