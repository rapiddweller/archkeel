// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! When `self.a = v` is own state (AD-2260 rules 6 and 10): a syntactic proof in the scan.
//!
//! A method is a plain function: `C.m(other)` runs it with `other` as `self`. A write on the
//! receiver is own state only when the scan proves that no read runs a method of the class without
//! an instance. The premise is the scanned scope (the part roots); the check is a presence check, no
//! flow analysis. A class is NOT proven when, in the scan:
//! - a name that denotes it (also through an import or a module alias) is read other than as the
//!   callee of `C(...)` or in an annotation;
//! - another class has it as a base (any subclass);
//! - `__all__` lists it, or a star import takes its module;
//! - its module, or a module that imports it, reads `getattr`, `vars`, `setattr`, `delattr`,
//!   `type(x)`, `__class__` or `__dict__`.
//!
//! Missing observation is no proof: the write stays a window.

use std::collections::{HashMap, HashSet};

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, ExprCall, Stmt};

use super::super::uses_scan::Scan;
use crate::module::Module;

type Class = (String, String);

/// The classes `(module, class)` that the scan does not prove, with the cause of the first.
#[derive(Default)]
pub(crate) struct Unproven {
    classes: HashMap<Class, &'static str>,
    stars: HashSet<String>,
}

impl Unproven {
    pub(super) fn cause(&self, module: &str, class: &str) -> Option<&'static str> {
        let star = self.stars.contains(module).then_some("star import");
        let found = self.classes.get(&(module.to_owned(), class.to_owned()));
        found.copied().or(star)
    }
}

/// What one module reads.
#[derive(Default)]
struct Reads {
    chains: Vec<Vec<String>>,
    bases: Vec<Vec<String>>,
    listed: Vec<String>,
    classes: Vec<String>,
    dynamic: bool,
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

/// The string literals of an `__all__` list or tuple.
fn names(value: &Expr) -> Vec<String> {
    let (Expr::List(ruff_python_ast::ExprList { elts, .. })
    | Expr::Tuple(ruff_python_ast::ExprTuple { elts, .. })) = value
    else {
        return Vec::new();
    };
    let text = |item: &Expr| {
        item.as_string_literal_expr()
            .map(|s| s.value.to_str().to_owned())
    };
    elts.iter().filter_map(text).collect()
}

impl Reads {
    /// The left of an attribute access: a dotted name is read, any other expression is walked.
    fn base(&mut self, value: &Expr) {
        match dotted(value) {
            Some(chain) => {
                self.dynamic |=
                    (chain.iter()).any(|n| ["__class__", "__dict__"].contains(&n.as_str()));
                self.chains.push(chain);
            }
            None => self.visit_expr(value),
        }
    }
}

impl<'a> Visitor<'a> for Reads {
    fn visit_annotation(&mut self, _: &'a Expr) {}

    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        match stmt {
            Stmt::ClassDef(node) => {
                self.classes.push(node.name.to_string());
                let bases = node.arguments.iter().flat_map(|arguments| &arguments.args);
                self.bases.extend(bases.clone().filter_map(dotted));
                bases
                    .filter(|base| dotted(base).is_none())
                    .for_each(|b| self.visit_expr(b));
            }
            Stmt::Assign(node)
                if node
                    .targets
                    .iter()
                    .any(|t| dotted(t) == Some(vec!["__all__".into()])) =>
            {
                self.listed.extend(names(&node.value));
            }
            _ => {}
        }
        visitor::walk_stmt(self, stmt);
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            // `C(...)` constructs: the callee is no exposure; `getattr(x, ..)` and `type(x)` reflect.
            Expr::Call(ExprCall {
                func, arguments, ..
            }) => {
                match &**func {
                    Expr::Name(name) => {
                        self.dynamic |= ["getattr", "vars", "setattr", "delattr", "type"]
                            .contains(&name.id.as_str());
                    }
                    Expr::Attribute(node) => self.base(&node.value),
                    other => self.visit_expr(other),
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
                self.chains.extend(dotted(expr));
                self.base(&node.value);
            }
            Expr::Name(_) => self.chains.extend(dotted(expr)),
            _ => visitor::walk_expr(self, expr),
        }
    }
}

/// The class that a dotted name read in `module` denotes: a class of the module, an import of one
/// (`from m import C`), or `m.C` through a module alias.
fn resolve(scan: &Scan<'_>, module: &str, chain: &[String]) -> Option<Class> {
    let (first, rest) = chain.split_first()?;
    let Some((target, symbol)) = scan
        .imports
        .get(&(module, first.as_str()))
        .and_then(|o| o.first())
    else {
        return Some((module.to_owned(), first.clone()));
    };
    if let Some(symbol) = symbol {
        return Some(((*target).to_owned(), (*symbol).to_owned()));
    }
    // A module alias: the names after it are submodules of the scan until the first class.
    let mut at = (*target).to_owned();
    for name in rest {
        let child = format!("{at}.{name}");
        if !scan.modules.contains(child.as_str()) {
            return Some((at, name.clone()));
        }
        at = child;
    }
    None
}

/// The classes of the scan that are not proven, from one pass over each module.
pub(super) fn unproven<'m>(
    modules: impl Iterator<Item = &'m Module>,
    scan: &Scan<'_>,
    stars: &HashSet<String>,
) -> Unproven {
    let mut found = Unproven {
        stars: stars.clone(),
        ..Unproven::default()
    };
    let (mut defined, mut dynamic) = (HashMap::new(), HashSet::new());
    for module in modules {
        let (mut reads, name) = (Reads::default(), module.name.as_str());
        reads.visit_body(&module.tree.body);
        let resolved = |chains: &[Vec<String>]| -> Vec<Class> {
            chains
                .iter()
                .filter_map(|chain| resolve(scan, name, chain))
                .collect()
        };
        let listed = reads
            .listed
            .iter()
            .map(|class| (name.to_owned(), class.clone()));
        let causes = [
            (
                resolved(&reads.chains),
                "referenced other than by a construction or an annotation",
            ),
            (resolved(&reads.bases), "subclassed"),
            (listed.collect(), "exported through __all__"),
        ];
        for (classes, cause) in causes {
            classes.into_iter().for_each(|class| {
                found.classes.entry(class).or_insert(cause);
            });
        }
        if reads.dynamic {
            dynamic.insert(name.to_owned());
        }
        defined.insert(name.to_owned(), reads.classes);
    }
    // A dynamic read in a module covers its classes and each class that it imports.
    let own = dynamic
        .iter()
        .flat_map(|m| defined[m].iter().map(move |c| (m.clone(), c.clone())));
    let imported = scan
        .imports
        .iter()
        .filter(|((m, _), _)| dynamic.contains(*m));
    let imported = imported
        .flat_map(|(_, origins)| origins)
        .flat_map(|(target, symbol)| {
            let all = || defined.get(*target).cloned().unwrap_or_default();
            let named = symbol.map(|name| vec![name.to_owned()]);
            named
                .unwrap_or_else(all)
                .into_iter()
                .map(|class| ((*target).to_owned(), class))
        });
    for class in own.chain(imported.collect::<Vec<_>>()) {
        found.classes.entry(class).or_insert("dynamic access");
    }
    found
}
