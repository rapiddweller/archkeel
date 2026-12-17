// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Resolves import aliases and exported construct callables.

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, Stmt};
use ruff_text_size::{Ranged, TextRange};
use std::collections::HashSet;

use super::super::binders::Binders;
use super::super::support::Construct;
use crate::module::Module;

#[path = "constructs_exports.rs"]
mod exports;

/// The names that the imports of one module bind, wherever the import stands in the module.
#[derive(Default)]
pub(super) struct Aliases {
    pub(super) cast: HashSet<String>,
    pub(super) annotation_names: Vec<(String, String, Option<TextRange>)>,
    pub(super) literal: HashSet<String>,
    pub(super) annotated: HashSet<String>,
    pub(super) annotation_modules: Vec<(String, String, Option<TextRange>)>,
    pub(super) parameters: Vec<(String, TextRange)>,
    pub(super) annotation_star: bool,
    pub(super) typing: HashSet<String>,
    pub(super) loaders: HashSet<String>,
    pub(super) importlib: HashSet<String>,
    /// The first import of `builtins`, and the first star import from `typing` and from `importlib`.
    pub(super) builtins: Option<TextRange>,
    pub(super) callable_names: Vec<(String, Construct, String, Option<TextRange>)>,
    pub(super) typing_star: Option<TextRange>,
    pub(super) importlib_star: Option<TextRange>,
    pub(super) operator_star: Option<TextRange>,
    operator: HashSet<String>,
    builtin_modules: HashSet<String>,
    depth: usize,
    scope: String,
    body_range: Option<TextRange>,
}

impl Aliases {
    pub(super) fn comparison_attribute(&self, attr: &ruff_python_ast::ExprAttribute) -> bool {
        matches!(
            attr.attr.as_str(),
            "startswith" | "endswith" | "__eq__" | "__ne__" | "__contains__"
        ) || matches!(attr.attr.as_str(), "eq" | "ne" | "contains")
            && matches!(&*attr.value, Expr::Name(base) if self.operator.contains(base.id.as_str()))
    }

    pub(super) fn of(module: &Module) -> Self {
        let mut aliases = Self {
            scope: module.name.clone(),
            ..Self::default()
        };
        for stmt in &module.tree.body {
            aliases.visit_stmt(stmt);
        }
        aliases
    }

    /// The name that an import binds here: its scope and the range of the enclosing body.
    fn bound(&self, name: &str) -> (String, String, Option<TextRange>) {
        (name.to_owned(), self.scope.clone(), self.body_range)
    }

    fn import(&mut self, node: &ruff_python_ast::StmtImport, at: TextRange) {
        for alias in &node.names {
            let first = alias.name.as_str().split('.').next().unwrap_or_default();
            let bound = alias.asname.as_ref().map_or(first, |name| name.as_str());
            self.import_module(first, bound, alias.name.as_str() == first, at);
        }
    }

    fn import_module(&mut self, first: &str, bound: &str, whole: bool, at: TextRange) {
        match first {
            "typing" | "typing_extensions" => {
                self.typing.insert(bound.to_owned());
                if whole {
                    let entry = self.bound(bound);
                    self.annotation_modules.push(entry);
                }
            }
            "importlib" => {
                self.importlib.insert(bound.to_owned());
            }
            "operator" => {
                self.operator.insert(bound.to_owned());
            }
            "builtins" => {
                self.builtins.get_or_insert(at);
                self.builtin_modules.insert(bound.to_owned());
            }
            _ => {}
        }
    }

    fn import_from(&mut self, node: &ruff_python_ast::StmtImportFrom, at: TextRange) {
        if node.level != 0 {
            return;
        }
        let module = node.module.as_ref().map_or("", |name| name.as_str());
        for alias in &node.names {
            let bound = alias.asname.as_ref().unwrap_or(&alias.name).as_str();
            self.import_name(module, alias.name.as_str(), bound, at);
        }
    }

    fn callable(&mut self, bound: &str, construct: Construct) {
        let (name, scope, body) = self.bound(bound);
        self.callable_names.push((name, construct, scope, body));
    }

    fn import_name(&mut self, module: &str, name: &str, bound: &str, at: TextRange) {
        let top = self.depth == 0;
        match (module, name) {
            ("typing" | "typing_extensions", "Any") => {
                let entry = self.bound(bound);
                self.annotation_names.push(entry);
            }
            ("typing" | "typing_extensions", "Literal") if top => {
                self.literal.insert(bound.to_owned());
            }
            ("typing" | "typing_extensions", "Annotated") if top => {
                self.annotated.insert(bound.to_owned());
            }
            ("typing" | "typing_extensions", "cast") => {
                self.cast.insert(bound.to_owned());
                self.callable(bound, Construct::Cast);
            }
            ("typing" | "typing_extensions", "*") => {
                self.typing_star.get_or_insert(at);
                self.annotation_star |= module == "typing" && top;
            }
            ("importlib", "import_module" | "__import__") => {
                self.loaders.insert(bound.to_owned());
                self.callable(bound, Construct::DynamicImport);
            }
            ("importlib", "*") => {
                self.importlib_star.get_or_insert(at);
            }
            ("operator", "eq" | "ne" | "contains") => {
                self.callable(bound, Construct::StringLiteralCompare);
            }
            ("operator", "*") => {
                self.operator_star.get_or_insert(at);
            }
            ("builtins", name) => {
                self.builtins.get_or_insert(at);
                if let Some(construct) = builtin_callable(name) {
                    self.callable(bound, construct);
                }
            }
            _ => {}
        }
    }
}

impl<'a> Visitor<'a> for Aliases {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        match stmt {
            Stmt::Import(node) => self.import(node, stmt.range()),
            Stmt::ImportFrom(node) => self.import_from(node, stmt.range()),
            _ => {}
        }
        let params = match stmt {
            Stmt::FunctionDef(node) => &node.type_params,
            Stmt::ClassDef(node) => &node.type_params,
            Stmt::TypeAlias(node) => &node.type_params,
            _ => &None,
        };
        if let Some(params) = params {
            for param in &params.type_params {
                self.parameters
                    .push((param.name().to_string(), stmt.range()));
            }
        }
        let body = match stmt {
            Stmt::FunctionDef(node) => Some((node.name.as_str(), node.body.as_slice())),
            Stmt::ClassDef(node) => Some((node.name.as_str(), node.body.as_slice())),
            _ => None,
        };
        let old_scope = self.scope.len();
        let old_range = self.body_range;
        if let Some((name, body)) = body {
            self.depth += 1;
            self.scope.push('.');
            self.scope.push_str(name);
            self.body_range = body
                .first()
                .zip(body.last())
                .map(|(first, last)| TextRange::new(first.start(), last.end()));
        }
        visitor::walk_stmt(self, stmt);
        if body.is_some() {
            self.depth -= 1;
            self.scope.truncate(old_scope);
            self.body_range = old_range;
        }
    }
}

/// The builtin functions that a `forbidden_construct` rule can name, with the construct of each.
pub(super) const BUILTIN_CALLS: [(&str, Construct); 7] = [
    ("getattr", Construct::Getattr),
    ("hasattr", Construct::Hasattr),
    ("setattr", Construct::Setattr),
    ("delattr", Construct::Delattr),
    ("vars", Construct::Vars),
    ("eval", Construct::Eval),
    ("exec", Construct::Exec),
];

pub(super) fn builtin_construct(name: &str) -> Option<Construct> {
    BUILTIN_CALLS
        .iter()
        .find_map(|(word, construct)| (*word == name).then_some(*construct))
}

fn builtin_callable(name: &str) -> Option<Construct> {
    (name == "__import__")
        .then_some(Construct::DynamicImport)
        .or_else(|| builtin_construct(name))
}

pub(super) struct NamedCalls {
    pub(super) loaders: HashSet<String>,
    pub(super) importlibs: HashSet<String>,
    pub(super) casts: HashSet<String>,
    pub(super) typing_modules: HashSet<String>,
    pub(super) builtin_modules: HashSet<String>,
}

pub(super) fn named_calls(module: &Module, binders: &Binders) -> NamedCalls {
    let unique = binders.unique();
    let mut loaders = HashSet::new();
    let mut importlibs = HashSet::new();
    let mut casts = HashSet::new();
    let mut typing_modules = HashSet::new();
    let mut builtin_modules = HashSet::new();
    for stmt in &module.tree.body {
        if let Stmt::Import(node) = stmt {
            builtin_modules.extend(builtin_names(node, &unique));
        }
        let (aliases, wanted, target) = match stmt {
            Stmt::ImportFrom(node)
                if node.level == 0
                    && node
                        .module
                        .as_ref()
                        .is_some_and(|name| name.as_str() == "importlib") =>
            {
                (&node.names, "import_module", &mut loaders)
            }
            Stmt::ImportFrom(node)
                if node.level == 0
                    && node.module.as_ref().is_some_and(|name| {
                        matches!(name.as_str(), "typing" | "typing_extensions")
                    }) =>
            {
                (&node.names, "cast", &mut casts)
            }
            Stmt::Import(node) => (&node.names, "importlib", &mut importlibs),
            _ => continue,
        };
        for alias in aliases {
            let name = alias.asname.as_ref().unwrap_or(&alias.name).as_str();
            if alias.name.as_str() == wanted && unique.contains(name) {
                target.insert(name.to_owned());
            }
        }
        let Stmt::Import(node) = stmt else {
            continue;
        };
        for alias in &node.names {
            let name = alias.asname.as_ref().unwrap_or(&alias.name).as_str();
            if matches!(alias.name.as_str(), "typing" | "typing_extensions")
                && unique.contains(name)
            {
                typing_modules.insert(name.to_owned());
            }
        }
    }
    NamedCalls {
        loaders,
        importlibs,
        casts,
        typing_modules,
        builtin_modules,
    }
}

/// The names that `import builtins` binds once in the module.
fn builtin_names(node: &ruff_python_ast::StmtImport, unique: &HashSet<String>) -> Vec<String> {
    let names = node
        .names
        .iter()
        .filter(|alias| alias.name.as_str() == "builtins");
    names
        .map(|alias| alias.asname.as_ref().unwrap_or(&alias.name).as_str())
        .filter(|name| unique.contains(*name))
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
#[path = "../../tests/unit/survey/constructs_aliases_tests.rs"]
mod tests;
