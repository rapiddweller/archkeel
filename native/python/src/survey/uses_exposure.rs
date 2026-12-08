// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The classes whose methods can run with a receiver that is no instance (AD-2260 rules 6 and 10).
//!
//! `self.a = v` is own state only when `self` is an instance of the class. A method is a plain
//! function: `Local.patch(Store)` runs it with the class `Store` as `self`, and the write changes
//! `Store`. So a class is *exposed* when its name can reach a call of its methods without an
//! instance: it is read other than as the callee of a construction `Local(...)`, as a base of a
//! class, or in an annotation (an attribute access on it, an argument, an assignment, a container,
//! a return, an import that does the same in another module of the scan). A module that reads
//! `type(x)` or `__class__`, or that another module star-imports, exposes each of its classes. A
//! class whose body calls `super` inside a decorated function (a classmethod or a staticmethod
//! gives the plain function of the base) exposes its bases. An exposed class exposes its bases, also
//! in another module. An exposed class is not bounded: its writes stay windows.

use std::collections::{HashMap, HashSet};

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, ExprAttribute, ExprCall, Stmt, StmtClassDef};

use super::super::uses_scan::Scan;
use crate::module::Module;

/// The classes `(module, class)` that a method can reach without an instance.
#[derive(Default)]
pub(crate) struct Exposed {
    classes: HashSet<(String, String)>,
    modules: HashSet<String>,
}

impl Exposed {
    pub(super) fn contains(&self, module: &str, class: &str) -> bool {
        self.modules.contains(module)
            || self
                .classes
                .contains(&(module.to_owned(), class.to_owned()))
    }
}

/// What one module reads: the dotted names that stand in an exposing place, the module-level
/// classes with their bases of the module, and whether it reflects on a class.
#[derive(Default)]
struct Reads {
    chains: Vec<Vec<String>>,
    /// Each module-level class with the dotted names of its bases.
    bases: HashMap<String, Vec<Vec<String>>>,
    /// The module-level classes with a `super` call in a decorated function of their body.
    supers: HashSet<String>,
    reflects: bool,
    depth: usize,
    /// The module-level class that the walk is in, and the decorated functions around the place.
    class: Option<String>,
    decorated: usize,
}

fn dotted(expr: &Expr) -> Option<Vec<String>> {
    match expr {
        Expr::Name(name) => Some(vec![name.id.to_string()]),
        Expr::Attribute(node) => {
            let mut chain = dotted(&node.value)?;
            chain.push(node.attr.to_string());
            Some(chain)
        }
        _ => None,
    }
}

impl Reads {
    /// A name or a dotted name in a place that is not a construction, a base or an annotation.
    fn exposing(&mut self, expr: &Expr) {
        if let Some(chain) = dotted(expr) {
            self.chains.push(chain);
        }
    }
}

impl<'a> Visitor<'a> for Reads {
    fn visit_annotation(&mut self, _: &'a Expr) {}

    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        if let Stmt::ClassDef(node) = stmt {
            let top = self.depth == 0;
            if top {
                self.class(node);
                self.class = Some(node.name.to_string());
            }
            self.depth += 1;
            for decorator in &node.decorator_list {
                self.visit_expr(&decorator.expression);
            }
            let bases = node.arguments.iter().flat_map(|arguments| &arguments.args);
            for base in bases.filter(|base| dotted(base).is_none()) {
                self.visit_expr(base);
            }
            for keyword in node
                .arguments
                .iter()
                .flat_map(|arguments| &arguments.keywords)
            {
                self.visit_expr(&keyword.value);
            }
            self.visit_body(&node.body);
            self.depth -= 1;
            if top {
                self.class = None;
            }
            return;
        }
        if let Stmt::FunctionDef(node) = stmt {
            let decorated = usize::from(!node.decorator_list.is_empty());
            self.depth += 1;
            self.decorated += decorated;
            visitor::walk_stmt(self, stmt);
            self.decorated -= decorated;
            self.depth -= 1;
            return;
        }
        visitor::walk_stmt(self, stmt);
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Call(ExprCall {
                func, arguments, ..
            }) => {
                // `Local(...)` constructs: the callee name is no exposure. Its base is read below.
                match &**func {
                    Expr::Name(name) if name.id.as_str() == "type" && arguments.args.len() == 1 => {
                        self.reflects = true;
                    }
                    Expr::Name(name) if name.id.as_str() == "super" => self.super_call(),
                    Expr::Name(_) => {}
                    Expr::Attribute(node) => self.attribute(node, false),
                    other => self.visit_expr(other),
                }
                for argument in &arguments.args {
                    self.visit_expr(argument);
                }
                for keyword in &arguments.keywords {
                    self.visit_expr(&keyword.value);
                }
            }
            Expr::Attribute(node) => self.attribute(node, true),
            Expr::Name(_) => self.exposing(expr),
            _ => visitor::walk_expr(self, expr),
        }
    }
}

impl Reads {
    /// A `super` call in a decorated function of a module-level class: a classmethod or a staticmethod
    /// gives the plain function of the base.
    fn super_call(&mut self) {
        if self.decorated > 0 {
            self.supers.extend(self.class.clone());
        }
    }

    /// An attribute access exposes the class that stands left of it. The attribute itself stands
    /// in an exposing place when it is not the callee of a call.
    fn attribute(&mut self, node: &ExprAttribute, loose: bool) {
        if node.attr.as_str() == "__class__" {
            self.reflects = true;
        }
        match dotted(&node.value) {
            Some(base) => {
                self.reflects |= base.iter().any(|name| name == "__class__");
                let mut whole = base.clone();
                self.chains.push(base);
                if loose {
                    whole.push(node.attr.to_string());
                    self.chains.push(whole);
                }
            }
            None => self.visit_expr(&node.value),
        }
    }

    fn class(&mut self, node: &StmtClassDef) {
        let bases = node
            .arguments
            .iter()
            .flat_map(|arguments| &arguments.args)
            .filter_map(dotted)
            .collect();
        self.bases.insert(node.name.to_string(), bases);
    }
}

/// The exposed classes of the scan.
pub(super) fn exposed<'m>(
    modules: impl Iterator<Item = &'m Module>,
    scan: &Scan<'_>,
    stars: &HashSet<String>,
) -> Exposed {
    type Class = (String, String);
    let mut found = Exposed {
        modules: stars.clone(),
        ..Exposed::default()
    };
    // The bases of each class of the scan, and the classes to start from.
    let mut graph: HashMap<Class, Vec<Class>> = HashMap::new();
    let mut seeds: Vec<Class> = Vec::new();
    let mut all: HashMap<String, Vec<Class>> = HashMap::new();
    for module in modules {
        let mut reads = Reads::default();
        reads.visit_body(&module.tree.body);
        let name = module.name.as_str();
        for chain in &reads.chains {
            seeds.extend(resolve(scan, name, chain));
        }
        for (class, chains) in &reads.bases {
            let bases: Vec<Class> = chains
                .iter()
                .filter_map(|c| resolve(scan, name, c))
                .collect();
            let key = (name.to_owned(), class.clone());
            if reads.supers.contains(class) {
                seeds.extend(bases.iter().cloned());
            }
            all.entry(name.to_owned()).or_default().push(key.clone());
            graph.insert(key, bases);
        }
        if reads.reflects {
            found.modules.insert(module.name.clone());
        }
    }
    // A module that reflects, or that is star-imported, exposes each of its classes.
    for module in &found.modules {
        seeds.extend(all.get(module).into_iter().flatten().cloned());
    }
    // An exposed class exposes its bases: their methods are inherited, also from another module.
    while let Some(class) = seeds.pop() {
        if found.classes.insert(class.clone()) {
            seeds.extend(graph.get(&class).into_iter().flatten().cloned());
        }
    }
    found
}

/// The class that the names after a module of the scan reach: the first name that is no submodule.
fn descend(scan: &Scan<'_>, mut at: String, rest: &[String]) -> Option<(String, String)> {
    for segment in rest {
        let child = format!("{at}.{segment}");
        if !scan.modules.contains(child.as_str()) {
            return Some((at, segment.clone()));
        }
        at = child;
    }
    None
}

/// The class `(module, class)` that a dotted name read in `module` can denote.
fn resolve(scan: &Scan<'_>, module: &str, chain: &[String]) -> Option<(String, String)> {
    let (first, rest) = chain.split_first()?;
    match scan
        .imports
        .get(&(module, first.as_str()))
        .map(Vec::as_slice)
    {
        None => Some((module.to_owned(), first.clone())),
        Some(origins) => {
            let (target, symbol) = origins.first()?;
            match symbol {
                Some(symbol) => Some(((*target).to_owned(), (*symbol).to_owned())),
                None => descend(scan, (*target).to_owned(), rest),
            }
        }
    }
}
