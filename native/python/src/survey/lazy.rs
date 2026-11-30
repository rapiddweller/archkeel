// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The written targets of `import_module` calls in a module-level `__getattr__` (AD-560, AD-1780).
//!
//! Each retained target comes from a finite set that the table and call name. This evidence
//! supplies edges. It cannot close a runtime window or prove what the function publishes.

use std::collections::{BTreeSet, HashMap, HashSet};

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, Stmt, StmtFunctionDef};

use super::binders::{first_part, Binders};
use super::hazards;
use super::lazy_flow::{self as flow, Call, Callee};
use super::lazy_table as table;
use super::literal::resolve_relative as resolve;
use super::literal::{self, Load};
use crate::module::Module;

#[cfg(test)]
#[path = "lazy_table_tests.rs"]
mod tests;

/// The targets of each module, in the order of `modules`.
pub(super) fn find(
    modules: &[Module],
    binders: &[Binders],
    namespace: &str,
    loader_replaced: bool,
) -> Vec<Vec<Load>> {
    let known: HashMap<&str, usize> = modules
        .iter()
        .enumerate()
        .map(|(index, module)| (module.name.as_str(), index))
        .collect();
    let world = World {
        modules,
        binders,
        known,
        project: first_part(namespace),
    };
    (0..modules.len())
        .map(|index| world.of(index, loader_replaced).unwrap_or_default())
        .collect()
}

struct World<'a> {
    modules: &'a [Module],
    binders: &'a [Binders],
    known: HashMap<&'a str, usize>,
    project: &'a str,
}

impl World<'_> {
    fn of(&self, index: usize, loader_replaced: bool) -> Option<Vec<Load>> {
        let module = &self.modules[index];
        let count = |name: &str| self.count(index, name);
        let function = getattr(module, &count)?;
        let used = names(function);
        let table = table::find(module, &count, &used)?;
        let elsewhere = self.modules.iter().enumerate();
        if elsewhere
            .into_iter()
            .any(|(other, item)| other != index && item.text().contains(&table.name))
        {
            return None;
        }
        let mut found = Vec::new();
        for call in flow::analyze(function, &table, callee(module, &count)) {
            if call.fixed && loader_replaced {
                continue;
            }
            let Some(candidates) = Self::candidates(&call) else {
                continue;
            };
            found.extend(
                candidates
                    .into_iter()
                    .filter(|target| call.fixed || (target != &module.name && self.imports(target)))
                    .map(|target| Load {
                        range: call.range,
                        target,
                        fixed: call.fixed,
                    }),
            );
        }
        Some(found)
    }

    /// How often a binder binds the name in the module. A star import binds a name only when the
    /// module that it names has a literal `__all__` that lists the name; any other star import
    /// makes the count unknown.
    fn count(&self, index: usize, name: &str) -> Option<usize> {
        let own = &self.binders[index];
        if let Some(count) = own.count(name) {
            return Some(count);
        }
        let count = own.count_beside_stars(name)?;
        for (level, module) in &own.stars {
            let dots = ".".repeat(*level as usize);
            let target = match *level {
                0 => module.clone(),
                _ => resolve(
                    &format!("{dots}{module}"),
                    &table::parent(&self.modules[index]),
                )?,
            };
            let other = &self.binders[*self.known.get(target.as_str())?];
            if !other.all_literal || other.all_exports.contains(name) {
                return None;
            }
        }
        Some(count)
    }

    /// A computed table candidate that is itself a loader cannot stand for the modules it loads.
    fn candidates(call: &Call) -> Option<BTreeSet<String>> {
        let none = [String::new()];
        let packages: &[String] = call.packages.as_deref().unwrap_or(&none);
        let mut out = BTreeSet::new();
        for name in &call.names {
            for package in packages {
                let relative = name.starts_with('.');
                let given = call.packages.is_some() && !package.is_empty();
                let resolved = match (relative, given) {
                    (false, _) => name.clone(),
                    (true, true) => match resolve(name, package) {
                        Some(found) => found,
                        None => continue,
                    },
                    (true, false) => continue,
                };
                out.insert(resolved);
            }
        }
        if !out
            .iter()
            .all(|name| name.split('.').all(archkeel_facts::identity::is_identifier))
        {
            return None;
        }
        if !call.fixed {
            out.retain(|name| hazards::hazard(name).is_none());
        }
        Some(out)
    }

    /// True when the candidate is an import: outside the project, a module of it, or a name that
    /// the survey cannot show to be absent from a regular package.
    fn imports(&self, target: &str) -> bool {
        if first_part(target) != self.project || self.known.contains_key(target) {
            return true;
        }
        let mut prefix = String::new();
        for part in target.split('.') {
            let parent = prefix.clone();
            if !prefix.is_empty() {
                prefix.push('.');
            }
            prefix.push_str(part);
            if !self.known.contains_key(prefix.as_str()) {
                // The first missing part: its package must be a module that never names `__path__`.
                let package = self.known.get(parent.as_str());
                return package.is_none_or(|at| self.modules[*at].text().contains("__path__"));
            }
        }
        true
    }
}

/// The module-level `def __getattr__(name)`, bound once, plain.
fn getattr<'a>(
    module: &'a Module,
    count: &dyn Fn(&str) -> Option<usize>,
) -> Option<&'a StmtFunctionDef> {
    if count("__getattr__") != Some(1) {
        return None;
    }
    module.tree.body.iter().find_map(|stmt| match stmt {
        Stmt::FunctionDef(node)
            if node.name.as_str() == "__getattr__"
                && !node.is_async
                && node.decorator_list.is_empty()
                && node.type_params.is_none() =>
        {
            Some(node)
        }
        _ => None,
    })
}

/// The names that the body of the function reads.
fn names(function: &StmtFunctionDef) -> HashSet<String> {
    struct Names(HashSet<String>);
    impl<'a> Visitor<'a> for Names {
        fn visit_expr(&mut self, expr: &'a Expr) {
            if let Expr::Name(node) = expr {
                self.0.insert(node.id.to_string());
            }
            visitor::walk_expr(self, expr);
        }
    }
    let mut walk = Names(HashSet::new());
    walk.visit_body(&function.body);
    walk.0
}

/// The number of `from importlib import import_module` statements.
struct Imports(usize);

impl<'a> Visitor<'a> for Imports {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        if let Stmt::ImportFrom(node) = stmt {
            let named = matches!(node.names.as_slice(), [alias]
                if alias.name.as_str() == "import_module" && alias.asname.is_none());
            let module = node.module.as_ref().map(|name| name.as_str());
            if named && module == Some("importlib") && node.level == 0 {
                self.0 += 1;
            }
        }
        visitor::walk_stmt(self, stmt);
    }
}

fn callee(module: &Module, count: &dyn Fn(&str) -> Option<usize>) -> Callee {
    let mut walk = Imports(0);
    walk.visit_body(&module.tree.body);
    let plain = literal::plain_importlib(&module.tree);
    Callee {
        from_import: walk.0 > 0 && count("import_module") == Some(walk.0),
        plain: plain > 0 && count("importlib") == Some(plain),
    }
}
