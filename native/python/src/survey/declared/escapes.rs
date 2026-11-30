// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The writes to a class that its body does not show, and the classes that escape (AD-518,
//! rules 7 and 8): one fail-closed visitor of a module, in the shape of `uses.rs`.
//!
//! An attribute store or deletion can run a descriptor or a class hook. The visitor opens
//! the class inventories of the module at that site. `setattr`, `delattr`, `vars` and uses
//! of `__setattr__` or `__delattr__` also open the inventories.
//!
//! A class of the module body escapes in each use of its name but
//! four: a call of it, a base of a class, an attribute load on it, and an annotation. A name that
//! is passed, stored, returned or decorated may be written by code that the scan does not link.
//!
//! The same visitor reads the names that an import brings from another module of the scan. The
//! class of a `from m import C` that escapes in the importing module has an open inventory in `m`. A
//! write whose base, or a `setattr`, `delattr` or `__setattr__` call whose argument, reaches an
//! imported name opens the module of that import, and so does a use of an imported module path
//! (`q.C`) that is no call, base, attribute load or annotation.

use std::collections::{HashMap, HashSet};

use archkeel_facts::{ImportFact, Record};
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{
    Expr, ExprAttribute, ExprCall, ExprContext, Parameter, Stmt, StmtClassDef, StmtFunctionDef,
};
use ruff_text_size::{Ranged, TextRange};

use crate::module::Module;

/// What the visitor finds in a module.
#[derive(Default)]
pub(in crate::survey) struct Escapes {
    /// A write whose effect can reach any class inventory in the module.
    pub open: bool,
    names: HashMap<String, NamedEscape>,
}

impl Escapes {
    /// A named escape can open the class even when its module has no attribute write.
    pub(super) fn named(&self, name: &str) -> Option<NamedEscape> {
        HashMap::get(&self.names, name).copied()
    }
}

#[derive(Clone, Copy)]
pub(super) enum NamedEscape {
    One(EscapeSite),
    Several,
}

#[derive(Clone, Copy)]
pub(super) struct EscapeSite {
    module: usize,
    range: TextRange,
}

impl EscapeSite {
    /// The first escape cannot run until the call has run in this body.
    pub(super) fn follows(self, module: usize, tail: &[Stmt]) -> bool {
        self.module == module
            && tail
                .iter()
                .take_while(|stmt| matches!(stmt, Stmt::Expr(_) | Stmt::Assign(_)))
                .any(|stmt| stmt.range().contains_range(self.range))
    }
}

fn remember(out: &mut HashMap<String, NamedEscape>, name: String, site: NamedEscape) {
    HashMap::entry(out, name)
        .and_modify(|seen| *seen = NamedEscape::Several)
        .or_insert(site);
}

/// What a name that an import binds is: the module of the scan that it comes from and, for a
/// `from m import C`, the name `C` (a module path has none).
struct Origin {
    module: String,
    symbol: Option<String>,
}

/// The escapes of each module of the scan, in the order of `modules`: its own, and the ones that
/// the other modules cause through their imports.
pub(in crate::survey) fn all(modules: &[Module], imports: &[Record<ImportFact>]) -> Vec<Escapes> {
    let scan: HashSet<&str> = modules.iter().map(|module| module.name.as_str()).collect();
    let mut foreign: HashMap<&str, HashMap<String, Origin>> = HashMap::new();
    for record in imports {
        let data = record.data.data();
        let (Some(binding), target) = (&data.binding, data.target_module.as_str()) else {
            continue;
        };
        let child = data
            .symbol
            .as_ref()
            .map(|symbol| format!("{target}.{symbol}"));
        let origin = match (&data.symbol, child) {
            (Some(_), Some(child)) if scan.contains(child.as_str()) => Origin {
                module: child,
                symbol: None,
            },
            (symbol, _) => Origin {
                module: target.to_owned(),
                symbol: symbol.clone(),
            },
        };
        if scan.contains(origin.module.as_str()) {
            foreign
                .entry(data.source_module.as_str())
                .or_default()
                .insert(binding.clone(), origin);
        }
    }
    let mut opened = false;
    let mut named = HashMap::new();
    let mut found: Vec<Escapes> = Vec::new();
    let empty = HashMap::new();
    for (index, module) in modules.iter().enumerate() {
        let imported = foreign.get(module.name.as_str()).unwrap_or(&empty);
        let (own, cross) = scan_module(index, &module.tree.body, imported);
        found.push(own);
        opened |= cross.opened;
        for (name, site) in cross.escaped {
            remember(&mut named, name, site);
        }
    }
    // A write or an escape through an import reaches a class by a name that the scan cannot tie to
    // one module (a re-export), so it holds for each module: the stricter form.
    for escapes in &mut found {
        escapes.open |= opened;
        for (name, site) in &named {
            remember(&mut escapes.names, name.clone(), *site);
        }
    }
    found
}

/// The escapes of one module body, and what its imports let it do to other modules.
fn scan_module(
    module: usize,
    body: &[Stmt],
    imported: &HashMap<String, Origin>,
) -> (Escapes, Cross) {
    let classes: HashSet<&str> = body
        .iter()
        .filter_map(|statement| match statement {
            Stmt::ClassDef(node) => Some(node.name.as_str()),
            _ => None,
        })
        .collect();
    let mut walk = Walk {
        module,
        classes,
        imported,
        found: Escapes::default(),
        cross: Cross::default(),
        annotation: false,
    };
    walk.visit_body(body);
    (walk.found, walk.cross)
}

/// What a module does to the classes of the others: a write through an import, and the names of
/// the imported classes that escape in it.
#[derive(Default)]
struct Cross {
    opened: bool,
    escaped: HashMap<String, NamedEscape>,
}

struct Walk<'a> {
    module: usize,
    /// The names of the classes of the module body.
    classes: HashSet<&'a str>,
    imported: &'a HashMap<String, Origin>,
    found: Escapes,
    cross: Cross,
    /// The walk is in an annotation, where a class name is no escape.
    annotation: bool,
}

impl Walk<'_> {
    fn annotated(&mut self, expr: &Expr) {
        let before = std::mem::replace(&mut self.annotation, true);
        self.visit_expr(expr);
        self.annotation = before;
    }

    fn function(&mut self, node: &StmtFunctionDef) {
        for decorator in &node.decorator_list {
            self.visit_decorator(decorator);
        }
        self.visit_parameters(&node.parameters);
        if let Some(returns) = &node.returns {
            self.annotated(returns);
        }
        self.visit_body(&node.body);
    }

    fn class(&mut self, node: &StmtClassDef) {
        for decorator in &node.decorator_list {
            self.visit_decorator(decorator);
        }
        let arguments = node.arguments.as_deref();
        for base in arguments.map_or(&[][..], |arguments| &arguments.args) {
            match base {
                other if self.known(other) => {}
                other => self.visit_expr(other),
            }
        }
        for keyword in arguments.map_or(&[][..], |arguments| &arguments.keywords) {
            self.visit_expr(&keyword.value);
        }
        self.visit_body(&node.body);
    }

    fn call(&mut self, call: &ExprCall) {
        let writer = match &*call.func {
            Expr::Name(callee) => matches!(callee.id.as_str(), "setattr" | "delattr" | "vars"),
            Expr::Attribute(callee) => {
                matches!(callee.attr.as_str(), "__setattr__" | "__delattr__")
            }
            _ => false,
        };
        if writer {
            self.found.open = true;
            self.reach(&call.func);
            for argument in &call.arguments.args {
                self.reach(argument);
            }
        }
        match &*call.func {
            callee if self.known(callee) => {}
            other => self.visit_expr(other),
        }
        for argument in &call.arguments.args {
            self.visit_expr(argument);
        }
        for keyword in &call.arguments.keywords {
            self.visit_expr(&keyword.value);
        }
    }

    /// True for the name of a class of the module, of an imported class, or a path below an
    /// imported module: a call, a base and an attribute load may hold it.
    fn known(&self, expr: &Expr) -> bool {
        match expr {
            Expr::Name(name) => {
                let name = name.id.as_str();
                let class = self
                    .imported
                    .get(name)
                    .is_some_and(|origin| origin.symbol.is_some());
                class || self.classes.contains(name)
            }
            Expr::Attribute(node) => self.module_path(&node.value),
            _ => false,
        }
    }

    /// A path of attributes whose root is a name that an import binds to a module.
    fn module_path(&self, expr: &Expr) -> bool {
        match expr {
            Expr::Name(name) => self
                .imported
                .get(name.id.as_str())
                .is_some_and(|origin| origin.symbol.is_none()),
            Expr::Attribute(node) => self.module_path(&node.value),
            _ => false,
        }
    }

    /// A use that reaches an imported name can write the class that it holds.
    fn reach(&mut self, expr: &Expr) {
        let mut names = Names::default();
        names.visit_expr(expr);
        let reached = names
            .found
            .iter()
            .any(|name| self.imported.contains_key(name.as_str()));
        self.cross.opened |= reached;
    }

    fn attribute(&mut self, node: &ExprAttribute) {
        let name = node.attr.as_str();
        if matches!(node.ctx, ExprContext::Store | ExprContext::Del)
            || matches!(name, "__setattr__" | "__delattr__")
        {
            self.found.open = true;
            self.reach(&node.value);
        }
        // A path below an imported module that is no call, base or attribute load reaches its
        // class: the module opens.
        self.cross.opened |= !self.annotation && self.module_path(&node.value);
        // An attribute load on a class is no escape of the class.
        match &*node.value {
            base if self.known(base) => {}
            other => self.visit_expr(other),
        }
    }
}

/// The names that an expression reads.
#[derive(Default)]
struct Names {
    found: Vec<String>,
}

impl<'a> Visitor<'a> for Names {
    fn visit_expr(&mut self, expr: &'a Expr) {
        if let Expr::Name(name) = expr {
            self.found.push(name.id.to_string());
        }
        visitor::walk_expr(self, expr);
    }
}

impl<'a> Visitor<'a> for Walk<'_> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        match stmt {
            Stmt::FunctionDef(node) => self.function(node),
            Stmt::ClassDef(node) => self.class(node),
            Stmt::AnnAssign(node) => {
                self.visit_expr(&node.target);
                self.annotated(&node.annotation);
                node.value.iter().for_each(|value| self.visit_expr(value));
            }
            _ => visitor::walk_stmt(self, stmt),
        }
    }

    fn visit_parameter(&mut self, parameter: &'a Parameter) {
        if let Some(annotation) = &parameter.annotation {
            self.annotated(annotation);
        }
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Attribute(node) => {
                self.attribute(node);
                return;
            }
            Expr::Call(call) => {
                self.call(call);
                return;
            }
            Expr::Name(name) if !self.annotation && name.ctx == ExprContext::Load => {
                let site = NamedEscape::One(EscapeSite {
                    module: self.module,
                    range: name.range(),
                });
                let name = name.id.as_str();
                if self.classes.contains(name) {
                    remember(&mut self.found.names, name.to_owned(), site);
                }
                match self.imported.get(name) {
                    Some(Origin {
                        symbol: Some(symbol),
                        ..
                    }) => {
                        remember(&mut self.cross.escaped, symbol.clone(), site);
                    }
                    Some(_) => self.cross.opened = true,
                    None => {}
                }
            }
            _ => {}
        }
        visitor::walk_expr(self, expr);
    }
}
