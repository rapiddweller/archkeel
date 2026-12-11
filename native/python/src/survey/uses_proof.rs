// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! When `self.a = v` is own state (AD-2260 rules 6 and 10): a name-based presence proof.
//!
//! A method is a plain function: `C.m(other)` runs it with `other` as `self`. A write on the
//! receiver is own state only when the scan proves that nothing can call a method of the class
//! without an instance. The premise is the scanned scope (the part roots). The proof reads names,
//! no flow and no alias. A class is NOT proven when:
//! - its own module reads its name other than as the callee of `C(...)` or in an annotation (a
//!   base of another class is such a read: any subclass), or lists it in `__all__`;
//! - its name occurs in another module, except a bare name with its own distinct class binding;
//! - a star import takes its module;
//! - its module, or a module that imports its module, reads `getattr`, `vars`, `setattr`,
//!   `delattr`, `type(x)`, `__class__` or `__dict__`.
//!
//! Missing observation is no proof: the write stays a window.

use std::collections::{HashMap, HashSet};

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, ExprCall, Stmt};

use crate::module::Module;

use super::super::binders::Binders;

/// The classes of the scan whose own state is not proven, by module and class name.
#[derive(Default)]
pub(crate) struct Unproven {
    classes: HashMap<(String, String), &'static str>,
    modules: HashMap<String, &'static str>,
}

impl Unproven {
    /// Why the own state of the class is not proven, or `None` when it is.
    pub(super) fn cause(&self, module: &str, class: &str) -> Option<&'static str> {
        let own = self.classes.get(&(module.into(), class.into()));
        own.or_else(|| self.modules.get(module)).copied()
    }
}

/// What one module reads: every name, the names that stand in a non-neutral place, the classes it
/// defines, the names that `__all__` lists, and whether it reflects.
#[derive(Default)]
struct Reads {
    names: HashSet<String>,
    exposed: HashSet<String>,
    qualified: HashSet<String>,
    local_classes: HashSet<String>,
    classes: Vec<String>,
    listed: Vec<String>,
    dynamic: bool,
    annotation: bool,
}

impl Reads {
    fn of(module: &Module, binders: &Binders) -> Self {
        let mut reads = Self::default();
        reads.visit_body(&module.tree.body);
        if !reads.dynamic
            && !binders.accesses_namespace
            && !reads.names.contains("exec")
            && !reads.names.contains("eval")
        {
            for stmt in &module.tree.body {
                if let Stmt::ClassDef(class) = stmt {
                    let name = class.name.as_str();
                    if binders.count(name) == Some(1)
                        && class.decorator_list.is_empty()
                        && class.arguments.is_none()
                    {
                        reads.local_classes.insert(name.to_owned());
                    }
                }
            }
        }
        reads
    }

    fn may_name_foreign_class(&self, name: &str) -> bool {
        self.qualified.contains(name)
            || (self.names.contains(name) && !self.local_classes.contains(name))
    }

    fn name(&mut self, text: &str, neutral: bool) {
        self.names.insert(text.to_owned());
        if !neutral && !self.annotation {
            self.exposed.insert(text.to_owned());
        }
    }
}

impl<'a> Visitor<'a> for Reads {
    fn visit_annotation(&mut self, expr: &'a Expr) {
        self.annotation = true;
        self.visit_expr(expr);
        self.annotation = false;
    }

    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        match stmt {
            Stmt::ClassDef(node) => self.classes.push(node.name.to_string()),
            Stmt::ImportFrom(node) => {
                for alias in &node.names {
                    self.qualified.insert(alias.name.to_string());
                    self.name(alias.asname.as_ref().map_or("", |name| name.as_str()), true);
                }
            }
            Stmt::Assign(node) if node.targets.iter().any(is_all) => {
                let items = match &*node.value {
                    Expr::List(list) => &list.elts,
                    Expr::Tuple(tuple) => &tuple.elts,
                    _ => &Vec::new(),
                };
                let text = |item: &Expr| item.as_string_literal_expr().map(|s| s.value.to_string());
                self.listed.extend(items.iter().filter_map(text));
            }
            _ => {}
        }
        visitor::walk_stmt(self, stmt);
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            // `C(...)` constructs: the callee is a neutral read; reflection is a dynamic read.
            Expr::Call(ExprCall {
                func, arguments, ..
            }) => {
                if let Expr::Name(name) = &**func {
                    let reflects = ["getattr", "vars", "setattr", "delattr", "type"];
                    self.dynamic |= reflects.contains(&name.id.as_str());
                    self.name(name.id.as_str(), true);
                } else {
                    self.visit_expr(func);
                }
                arguments
                    .args
                    .iter()
                    .for_each(|argument| self.visit_expr(argument));
                arguments
                    .keywords
                    .iter()
                    .for_each(|keyword| self.visit_expr(&keyword.value));
            }
            Expr::Attribute(node) => {
                self.dynamic |= ["__class__", "__dict__"].contains(&node.attr.as_str());
                self.qualified.insert(node.attr.to_string());
                self.name(node.attr.as_str(), false);
                self.visit_expr(&node.value);
            }
            Expr::Name(name) => self.name(name.id.as_str(), false),
            _ => visitor::walk_expr(self, expr),
        }
    }
}

fn is_all(target: &Expr) -> bool {
    matches!(target, Expr::Name(name) if name.id.as_str() == "__all__")
}

/// The classes of the scan that are not proven, from one pass over each module.
pub(super) fn unproven<'m>(
    modules: impl Iterator<Item = (&'m Module, &'m Binders)>,
    imported_edges: impl Iterator<Item = (&'m str, &'m str)>,
    stars: &HashSet<String>,
) -> Unproven {
    let reads: Vec<(&str, Reads)> = modules
        .map(|(module, binders)| (module.name.as_str(), Reads::of(module, binders)))
        .collect();
    let mut found = Unproven::default();
    for module in stars {
        found
            .modules
            .insert(module.clone(), "a star import takes its module");
    }
    // The modules that import a module: a dynamic read there reaches its classes.
    let mut importers: HashMap<&str, Vec<&str>> = HashMap::new();
    for (importer, target) in imported_edges {
        importers.entry(target).or_default().push(importer);
    }
    for (name, own) in &reads {
        let dynamic = own.dynamic
            || (importers.get(name).into_iter().flatten())
                .any(|importer| reads.iter().any(|(m, r)| m == importer && r.dynamic));
        if dynamic {
            let cause = "a module reads it by reflection (`getattr`, `vars`, `type`, `__class__`, `__dict__`)";
            found.modules.entry((*name).to_owned()).or_insert(cause);
        }
        for class in &own.classes {
            let named_elsewhere = reads
                .iter()
                .any(|(m, r)| m != name && r.may_name_foreign_class(class));
            let cause = if named_elsewhere {
                "the class is named in another module"
            } else if own.exposed.contains(class) {
                "the class is read other than as a construction or an annotation"
            } else if own.listed.contains(class) {
                "the class is listed in `__all__`"
            } else {
                continue;
            };
            found
                .classes
                .insert(((*name).to_owned(), class.clone()), cause);
        }
    }
    found
}
