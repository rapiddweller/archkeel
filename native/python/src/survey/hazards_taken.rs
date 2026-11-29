// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Whether another module of the scan takes a name that a module binds (AD-1610).
//!
//! The import statement of a typed read (`hazards_reads.rs`) is no site when no other module takes
//! the binding: a module that takes `importlib`, `files` or `find_spec` from it reads the name as a
//! plain name that its own walk does not know as a hazard. `hazards::exposed` answers a wider
//! question for a declaration and counts each attribute of the same name anywhere; that makes the
//! common names `files` and `importlib` exposed in any large scan. This reads what resolves:
//!
//! - an import record that takes the name (`from home import name`) or star-imports the module or a
//!   module that imports it;
//! - an attribute chain whose import origin and attributes reach the name of the module
//!   (`import pkg.home` with `pkg.home.name`, `import pkg.home as m` with `m.name`), or end at the
//!   module or a package above it;
//! - a value use of the module object or of a package above it: it can hand the module on, so any
//!   attribute of it is read unseen;
//! - a string that is the name of a read by name (`getattr(home, "name")`, `hasattr`, `attrgetter`),
//!   or that ends in `.name` or starts with `name.`. A text equal to the name elsewhere is data.
//!
//! A computed read of the module (`getattr(home, n)`, `vars(home)`) is a site of the module that
//! makes it (AD-450), so it needs no count here.

use std::collections::{HashMap, HashSet};

use archkeel_facts::{ImportFact, Record};
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Alias, Expr, ExprContext, Identifier, Stmt, StmtImportFrom};

use crate::module::Module;
use crate::survey::hazards::{bindings, Site};

/// The calls that read an attribute by the name that a text gives.
const READS_BY_NAME: [&str; 5] = [
    "getattr",
    "hasattr",
    "attrgetter",
    "__getattribute__",
    "__getattr__",
];

/// The qualified parts of an attribute chain: the origins of its root name, then its attributes.
fn parts(
    root: &str,
    attributes: &[&str],
    bound: &HashMap<String, Vec<String>>,
) -> Vec<Vec<String>> {
    let origins = bound.get(root).cloned().unwrap_or_default();
    origins
        .iter()
        .map(|origin| {
            let mut all: Vec<String> = origin.split('.').map(str::to_owned).collect();
            all.extend(attributes.iter().map(|a| (*a).to_owned()));
            all
        })
        .collect()
}

/// True when the parts name `binding` of `home` (`home.binding`), or stop at `home` or at a package
/// above it: the value is then the module or a package that holds it, and it can be handed on.
fn reaches(all: &[String], home: &str, binding: &str) -> bool {
    let wanted: Vec<&str> = home.split('.').collect();
    let prefix = |len: usize| all[..len].iter().zip(&wanted).all(|(a, b)| a == b);
    let ends = all.len() <= wanted.len() && prefix(all.len());
    let named = all.len() > wanted.len() && prefix(wanted.len()) && all[wanted.len()] == binding;
    ends || named
}

/// What the imports of a module bind, with the relative ones resolved to absolute names:
/// `bindings` leaves them out, and `from .. import service as s` hands the module on by `s`.
fn resolved(module: &Module) -> HashMap<String, Vec<String>> {
    /// The absolute origins of the names of a relative `from` import.
    fn absolute(node: &StmtImportFrom, package: &[&str]) -> Vec<(String, String)> {
        let up = (node.level as usize).saturating_sub(1);
        if node.level == 0 || up > package.len() {
            return Vec::new();
        }
        let mut base: Vec<&str> = package[..package.len() - up].to_vec();
        base.extend(node.module.iter().flat_map(|m| m.as_str().split('.')));
        let name = |alias: &Alias| alias.name.as_str().to_owned();
        let local = |alias: &Alias| {
            alias
                .asname
                .as_ref()
                .map_or(name(alias), |a| a.as_str().to_owned())
        };
        (node.names.iter())
            .filter(|alias| alias.name.as_str() != "*")
            .map(|alias| {
                (
                    local(alias),
                    [base.as_slice(), &[alias.name.as_str()]].concat().join("."),
                )
            })
            .collect()
    }
    struct Relative<'m> {
        package: Vec<&'m str>,
        found: HashMap<String, Vec<String>>,
    }
    impl<'a> Visitor<'a> for Relative<'_> {
        fn visit_stmt(&mut self, stmt: &'a Stmt) {
            let pairs = match stmt {
                Stmt::ImportFrom(node) => absolute(node, &self.package),
                _ => Vec::new(),
            };
            for (local, origin) in pairs {
                self.found.entry(local).or_default().push(origin);
            }
            visitor::walk_stmt(self, stmt);
        }
    }
    let parts: Vec<&str> = module.name.split('.').collect();
    let is_package = module.rel.ends_with("__init__.py");
    let package = if is_package {
        parts
    } else {
        parts[..parts.len() - 1].to_vec()
    };
    let mut walk = Relative {
        package,
        found: bindings(&module.tree),
    };
    walk.visit_body(&module.tree.body);
    walk.found
}

/// The first part of a module name.
fn root(module: &str) -> &str {
    module.split('.').next().unwrap_or(module)
}

/// True when `origin` is the module `home` or a package above it.
fn origin_above(origin: &str, home: &str) -> bool {
    home == origin
        || home
            .strip_prefix(origin)
            .is_some_and(|rest| rest.starts_with('.'))
}

/// True when the first argument of a loader call is a text under the root package of `home`.
fn loads_under_root(call: &ruff_python_ast::ExprCall, home: &str) -> bool {
    match call.arguments.args.first() {
        Some(Expr::StringLiteral(text)) => root(text.value.to_str()) == root(home),
        _ => false,
    }
}

/// The reads of one other module that can take the name.
struct Takes<'a> {
    home: &'a str,
    binding: &'a str,
    bound: HashMap<String, Vec<String>>,
    taken: bool,
}

impl<'a> Visitor<'a> for Takes<'_> {
    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Attribute(_) => {
                let mut attributes: Vec<&str> = Vec::new();
                let mut base = expr;
                while let Expr::Attribute(node) = base {
                    attributes.push(Identifier::as_str(&node.attr));
                    base = &node.value;
                }
                attributes.reverse();
                if let Expr::Name(root) = base {
                    let found = parts(root.id.as_str(), &attributes, &self.bound);
                    self.taken |= found
                        .iter()
                        .any(|all| reaches(all, self.home, self.binding));
                    // The root is the base of the chain: no value use.
                    return;
                }
            }
            Expr::Name(node) if node.ctx == ExprContext::Load => {
                let origins = self.bound.get(node.id.as_str());
                let above = |origin: &String| origin_above(origin, self.home);
                self.taken |= origins.is_some_and(|all| all.iter().any(above));
            }
            Expr::StringLiteral(text) => {
                let text = text.value.to_str();
                let (dotted, prefix) = (format!(".{}", self.binding), format!("{}.", self.binding));
                self.taken |= text.ends_with(&dotted) || text.starts_with(&prefix);
            }
            Expr::Call(call) => {
                let callee = match &*call.func {
                    Expr::Name(node) => node.id.as_str(),
                    Expr::Attribute(node) => Identifier::as_str(&node.attr),
                    _ => "",
                };
                // A loader call returns the root package (`__import__("a.b")` gives `a`) or the module:
                // a chain of attributes from it can reach any module under that root.
                if matches!(callee, "__import__" | "import_module") {
                    self.taken |= loads_under_root(call, self.home);
                }
                if READS_BY_NAME.contains(&callee) {
                    let named = |arg: &Expr| matches!(arg, Expr::StringLiteral(text) if text.value.to_str() == self.binding);
                    self.taken |= call.arguments.args.iter().any(named);
                }
            }
            _ => {}
        }
        visitor::walk_expr(self, expr);
    }
}

/// True when a module of the scan other than the one that binds `binding` takes it.
fn taken(
    modules: &[Module],
    imports: &[Record<ImportFact>],
    (home, binding): (&str, &Option<String>),
) -> bool {
    let Some(binding) = binding.as_deref() else {
        return true;
    };
    // The module and each module that imports it: a star import of one of them gives the name.
    let all: Vec<&archkeel_facts::data::ImportData> = imports
        .iter()
        .map(|record| ImportFact::data(&record.data))
        .collect();
    let mut reach: HashSet<&str> = HashSet::from([home]);
    loop {
        let more: Vec<&str> = (all.iter())
            .filter(|data| reach.contains(data.target_module.as_str()))
            .map(|data| data.source_module.as_str())
            .filter(|source| !reach.contains(source))
            .collect();
        if more.is_empty() {
            break;
        }
        reach.extend(more);
    }
    let from_import = all.iter().any(|data| {
        let symbol = data.symbol.as_deref();
        (symbol.is_none() && data.target_module.as_str() == home)
            || (symbol == Some(binding) && data.target_module.as_str() == home)
            || (symbol == Some("*") && reach.contains(data.target_module.as_str()))
    });
    // The module itself counts: it can import itself (`from . import home as s`) and read `s.name`.
    from_import
        || modules.iter().any(|other| {
            let mut walk = Takes {
                home,
                binding,
                bound: resolved(other),
                taken: false,
            };
            walk.visit_body(&other.tree.body);
            walk.taken
        })
}

/// True when `site` is the statement of a typed read that no other module takes (AD-1610).
pub(in crate::survey) fn dropped(
    site: &Site,
    home: &str,
    modules: &[Module],
    imports: &[Record<ImportFact>],
) -> bool {
    site.typed && !taken(modules, imports, (home, &site.binding))
}
