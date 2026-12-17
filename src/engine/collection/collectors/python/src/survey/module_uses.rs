// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The uses of a whole-module binding (#1415, AD-708).
//!
//! `import app.lib` binds a module object; `app.lib._priv.secret()` then uses the name `_priv` of
//! `app.lib` as `from app.lib import _priv` does, without an import statement. Each attribute load
//! on a module of the scan, through a module binding and each child module of a chain, is a use of
//! that name: `imports.rs` writes it as an import record of its own, resolved as the `from`
//! import of the name. A chain stops at the first name that is no module of the scan.
//!
//! Each other use of the binding hands the module object on: a bare load, a chain that ends at a
//! module, a namespace attribute (`__dict__`, `__all__`, `__setattr__`, `__delattr__`), a store or a
//! delete. Then the names that the module object gives are not read, and the import of that
//! binding is no proof of its names (`symbols_known` is false). A name is a binding of the whole
//! module for the scan; a local name of the same spelling counts as the binding, which can only add
//! a record or withhold a proof.

use std::collections::{HashMap, HashSet};

use archkeel_facts::{ImportFact, Record};
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, ExprContext, Stmt, TypeParams};
use ruff_text_size::{Ranged, TextRange};

use super::bound::OVERLOAD;
use super::guard::Guard;
use super::module_scopes::{definition, resolve, Kind, Resolved, Scope};
use crate::module::{plain_name, Module};

/// AD-708: a whole-module import whose module object escapes gives names that the scan does not
/// read, so it is no proof of its names.
pub(super) fn unread_names(records: &mut [Record<ImportFact>], uses: &ModuleUses) {
    for record in records {
        if !matches!(record.payload(), ImportFact::Import(_)) {
            continue;
        }
        let data = record.import_mut();
        let key = (data.source_module.as_str().to_owned(), data.binding.clone());
        let (source, Some(binding)) = key else {
            continue;
        };
        if data.symbol.is_none() {
            let key = (source, binding);
            if uses.ambiguous.contains(&key) {
                data.written_binding = Some(false);
            }
            if uses.escaped.contains(&key) || uses.ambiguous.contains(&key) {
                data.symbols_known = false;
            }
        }
    }
}

/// The attributes of a module that are its namespace.
const NAMESPACE: [&str; 4] = ["__dict__", "__all__", "__setattr__", "__delattr__"];

/// One attribute load on a module of the scan.
pub(super) struct Use {
    /// The range of the attribute expression that ends at the name.
    pub range: TextRange,
    /// The module and the name of it that the load reads.
    pub module: String,
    pub name: String,
    /// The load sits in the body of `if TYPE_CHECKING:`.
    pub guarded: bool,
}

/// The uses of the module bindings of each module, in the order of `modules`.
#[derive(Default)]
pub(super) struct ModuleUses {
    pub uses: Vec<Vec<Use>>,
    pub overload_writes: HashSet<String>,
    /// Each (source module, binding) whose module object escapes.
    escaped: HashSet<(String, String)>,
    ambiguous: HashSet<(String, String)>,
}

/// The uses of each whole-module binding that `imports` states.
pub(super) fn find<'a>(
    modules: &[Module],
    (names, directories): (&HashSet<&str>, &HashSet<&str>),
    guards: &[Guard],
    imports: impl Iterator<Item = (&'a str, &'a str, &'a str)>,
) -> ModuleUses {
    let mut bindings: HashMap<&str, HashMap<&str, HashSet<String>>> = HashMap::new();
    for (source_module, binding, module) in imports {
        if names.contains(module) || directories.contains(module) {
            bindings
                .entry(source_module)
                .or_default()
                .entry(binding)
                .or_default()
                .insert(module.to_owned());
        }
    }
    let mut found = ModuleUses::default();
    for (module, guard) in modules.iter().zip(guards) {
        let mut walk = Walk {
            names,
            directories,
            bindings: bindings.get(module.name.as_str()),
            guard,
            guarded: false,
            in_type_params: false,
            overload_write: false,
            scopes: vec![Scope::of(Kind::Module, &module.tree.body, None)],
            uses: Vec::new(),
            escaped: HashSet::new(),
            ambiguous: HashSet::new(),
        };
        walk.visit_body(&module.tree.body);
        if walk.overload_write {
            found.overload_writes.insert(module.name.clone());
        }
        for binding in walk.escaped {
            found
                .escaped
                .insert((module.name.clone(), binding.to_owned()));
        }
        found.ambiguous.extend(
            walk.ambiguous
                .into_iter()
                .map(|binding| (module.name.clone(), binding.to_owned())),
        );
        found.uses.push(walk.uses);
    }
    found
}

/// The modules of the scan, and each dotted prefix of one: a package directory, also without
/// `__init__.py` (AD-450).
pub(super) fn module_names(modules: &[Module]) -> (HashSet<&str>, HashSet<&str>) {
    let names: HashSet<&str> = modules.iter().map(|module| module.name.as_str()).collect();
    let directories = names
        .iter()
        .copied()
        .flat_map(crate::names::packages)
        .collect();
    (names, directories)
}

struct Walk<'s, 'm> {
    names: &'s HashSet<&'m str>,
    directories: &'s HashSet<&'m str>,
    bindings: Option<&'s HashMap<&'m str, HashSet<String>>>,
    guard: &'s Guard,
    guarded: bool,
    in_type_params: bool,
    overload_write: bool,
    /// The scopes that enclose the walk, the module first (#1506).
    scopes: Vec<Scope>,
    uses: Vec<Use>,
    escaped: HashSet<&'m str>,
    ambiguous: HashSet<&'m str>,
}

impl<'m> Walk<'_, 'm> {
    fn module(&self, name: &str) -> bool {
        self.names.contains(name) || self.directories.contains(name)
    }

    /// What a name of a module binding reads at its place (#1506): the module, when only imports
    /// of one module bind it in its scope; maybe the module, when other bindings or other imports
    /// bind it too; nothing, when only other bindings bind it there.
    fn bound(&self, expr: &Expr) -> Option<Bound<'m>> {
        let Expr::Name(node) = expr else {
            return None;
        };
        let (binding, modules) = self.bindings?.get_key_value(node.id.as_str())?;
        match resolve(&self.scopes, node.id.as_str()) {
            Resolved::Imported if !self.in_type_params && modules.len() == 1 => {
                Some(Bound::Module(binding, modules.iter().next()?.clone()))
            }
            Resolved::Imported | Resolved::Either => Some(Bound::Either(binding)),
            Resolved::Value | Resolved::Unbound => None,
        }
    }

    fn scoped(&mut self, scope: Scope, walk: impl FnOnce(&mut Self)) {
        self.scopes.push(scope);
        walk(self);
        self.scopes.pop();
    }

    /// A chain `binding.a.b...`: a use of each name up to the first one that is no module. True
    /// when the chain starts at a module binding.
    fn chain(&mut self, expr: &Expr) -> bool {
        let mut links = Vec::new();
        let mut at = expr;
        while let Expr::Attribute(node) = at {
            links.push(node);
            at = &node.value;
        }
        let (binding, mut module) = match self.bound(at) {
            None => return false,
            Some(Bound::Module(binding, module)) => (binding, module),
            // The name may be the module: its uses are not read.
            Some(Bound::Either(binding)) => {
                self.ambiguous.insert(binding);
                return true;
            }
        };
        links.reverse();
        let last = links.len() - 1;
        for (index, node) in links.iter().enumerate() {
            let name = node.attr.as_str();
            let written = index == last && node.ctx != ExprContext::Load;
            if NAMESPACE.contains(&name) || written {
                self.escaped.insert(binding);
                return true;
            }
            self.uses.push(Use {
                range: node.range(),
                module: module.clone(),
                name: name.to_owned(),
                guarded: self.guarded,
            });
            let child = format!("{module}.{name}");
            if !self.module(&child) {
                return true;
            }
            module = child;
        }
        // The chain ends at a module: the module object is used as a value.
        self.escaped.insert(binding);
        true
    }
}

/// What a name of a module binding reads.
enum Bound<'m> {
    Module(&'m str, String),
    Either(&'m str),
}

impl<'a> Visitor<'a> for Walk<'_, '_> {
    fn visit_type_params(&mut self, params: &'a TypeParams) {
        // The resolver does not model Python's annotation scope.
        let outer = std::mem::replace(&mut self.in_type_params, true);
        visitor::walk_type_params(self, params);
        self.in_type_params = outer;
    }

    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        if let Some((scope, body)) = definition(self, stmt) {
            return self.scoped(scope, |walk| walk.visit_body(body));
        }
        if let Stmt::AnnAssign(node) = stmt {
            // A bare attribute annotation evaluates the receiver but does not store a value.
            if let (Expr::Attribute(attr), None) = (&*node.target, &node.value) {
                self.visit_expr(&attr.value);
                self.visit_annotation(&node.annotation);
                return;
            }
        }
        let Stmt::If(node) = stmt else {
            return visitor::walk_stmt(self, stmt);
        };
        self.visit_expr(&node.test);
        let before = self.guarded;
        self.guarded = before || self.guard.holds(&node.test);
        self.visit_body(&node.body);
        self.guarded = before;
        for clause in &node.elif_else_clauses {
            if let Some(test) = &clause.test {
                self.visit_expr(test);
            }
            let holds = clause.test.as_ref().is_some_and(|t| self.guard.holds(t));
            self.guarded = before || holds;
            self.visit_body(&clause.body);
            self.guarded = before;
        }
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        if let Some(receiver) = overload_write(expr) {
            self.overload_write |= super::module_scopes::imports(&self.scopes, receiver, "typing");
        }
        if matches!(expr, Expr::Attribute(_)) && self.chain(expr) {
            return;
        }
        if matches!(expr, Expr::Name(node) if node.ctx == ExprContext::Load) {
            if let Some(Bound::Module(binding, _) | Bound::Either(binding)) = self.bound(expr) {
                self.escaped.insert(binding);
            }
        }
        let scope = match expr {
            Expr::Lambda(node) => {
                if let Some(parameters) = &node.parameters {
                    self.visit_parameters(parameters);
                }
                let scope = Scope::lambda(node.parameters.as_deref(), &node.body);
                return self.scoped(scope, |walk| walk.visit_expr(&node.body));
            }
            Expr::ListComp(node) => Scope::comprehension(node.generators.iter()),
            Expr::SetComp(node) => Scope::comprehension(node.generators.iter()),
            Expr::DictComp(node) => Scope::comprehension(node.generators.iter()),
            Expr::Generator(node) => Scope::comprehension(node.generators.iter()),
            _ => return visitor::walk_expr(self, expr),
        };
        self.scoped(scope, |walk| visitor::walk_expr(walk, expr));
    }
}

fn overload_write(expr: &Expr) -> Option<&str> {
    match expr {
        Expr::Attribute(attr)
            if attr.ctx != ExprContext::Load && attr.attr.as_str() == OVERLOAD =>
        {
            plain_name(&attr.value)
        }
        Expr::Call(call) if super::attribute_writer::writer(&call.func) => {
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

#[cfg(test)]
#[path = "../../tests/unit/survey/module_uses_tests.rs"]
mod tests;
