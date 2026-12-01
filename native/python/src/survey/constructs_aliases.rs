// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Resolves import aliases and exported construct callables.

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, Stmt};
use ruff_text_size::{Ranged, TextRange};
use std::collections::{BTreeMap, BTreeSet, HashSet};

use super::super::binders::Binders;
use super::super::support::Construct;
use crate::module::Module;

/// The names that the imports of one module bind, wherever the import stands in the module.
#[derive(Default)]
pub(super) struct Aliases {
    pub(super) cast: HashSet<String>,
    pub(super) annotation_names: Vec<(String, String, Option<TextRange>)>,
    pub(super) literal: HashSet<String>,
    pub(super) annotated: HashSet<String>,
    pub(super) annotation_modules: Vec<(String, String, Option<TextRange>)>,
    pub(super) annotation_star: bool,
    pub(super) typing: HashSet<String>,
    pub(super) loaders: HashSet<String>,
    pub(super) importlib: HashSet<String>,
    /// The first import of `builtins`, and the first star import from `typing` and from `importlib`.
    pub(super) builtins: Option<TextRange>,
    pub(super) callable_names: Vec<(String, Construct, String, Option<TextRange>)>,
    pub(super) typing_star: Option<TextRange>,
    pub(super) importlib_star: Option<TextRange>,
    depth: usize,
    scope: String,
    body_range: Option<TextRange>,
}

impl Aliases {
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

    /// The names that this module binds at its top level to a construct callable.
    pub(super) fn exports(
        &self,
        module: &Module,
        binders: &Binders,
    ) -> BTreeMap<String, BTreeSet<Construct>> {
        let mut names: BTreeMap<String, BTreeSet<Construct>> = BTreeMap::new();
        for name in &self.cast {
            names
                .entry(name.clone())
                .or_default()
                .insert(Construct::Cast);
        }
        for name in &self.loaders {
            names
                .entry(name.clone())
                .or_default()
                .insert(Construct::DynamicImport);
        }
        for stmt in &module.tree.body {
            let (target, value) = match stmt {
                Stmt::Assign(node) => match node.targets.as_slice() {
                    [Expr::Name(target)] => (target.id.as_str(), &*node.value),
                    _ => continue,
                },
                Stmt::AnnAssign(node) => match (&*node.target, node.value.as_deref()) {
                    (Expr::Name(target), Some(value)) => (target.id.as_str(), value),
                    _ => continue,
                },
                _ => continue,
            };
            let constructs = self.callable_of(value, &names, binders);
            if !constructs.is_empty() {
                names
                    .entry(target.to_owned())
                    .or_default()
                    .extend(constructs);
            }
        }
        names
    }

    /// The constructs that the value of an assignment stands for: a builtin, an alias of this module,
    /// or `typing.cast` and `importlib.import_module` by attribute.
    fn callable_of(
        &self,
        value: &Expr,
        names: &BTreeMap<String, BTreeSet<Construct>>,
        binders: &Binders,
    ) -> BTreeSet<Construct> {
        match value {
            Expr::Name(name) => {
                let id = name.id.as_str();
                let builtin = builtin_construct(id).filter(|_| binders.builtin_visible(id));
                builtin
                    .into_iter()
                    .chain(names.get(id).into_iter().flatten().copied())
                    .collect()
            }
            Expr::Attribute(node) => {
                let base = matches!(&*node.value, Expr::Name(base)
                    if self.typing.contains(base.id.as_str()));
                let importlib = matches!(&*node.value, Expr::Name(base)
                    if self.importlib.contains(base.id.as_str()));
                let cast = (base && node.attr.as_str() == "cast").then_some(Construct::Cast);
                let load = (importlib
                    && matches!(node.attr.as_str(), "import_module" | "__import__"))
                .then_some(Construct::DynamicImport);
                cast.into_iter().chain(load).collect()
            }
            _ => BTreeSet::new(),
        }
    }

    fn import(&mut self, node: &ruff_python_ast::StmtImport, at: TextRange) {
        for alias in &node.names {
            let first = alias.name.as_str().split('.').next().unwrap_or_default();
            let bound = alias.asname.as_ref().map_or(first, |name| name.as_str());
            match first {
                "typing" | "typing_extensions" => {
                    self.typing.insert(bound.to_owned());
                    if alias.name.as_str() == first {
                        self.annotation_modules.push((
                            bound.to_owned(),
                            self.scope.clone(),
                            self.body_range,
                        ));
                    }
                }
                "importlib" => {
                    self.importlib.insert(bound.to_owned());
                }
                "builtins" => {
                    self.builtins.get_or_insert(at);
                }
                _ => {}
            }
        }
    }

    fn import_from(&mut self, node: &ruff_python_ast::StmtImportFrom, at: TextRange) {
        if node.level != 0 {
            return;
        }
        let module = node.module.as_ref().map_or("", |name| name.as_str());
        for alias in &node.names {
            let bound = alias.asname.as_ref().unwrap_or(&alias.name).as_str();
            match (module, alias.name.as_str()) {
                ("typing" | "typing_extensions", "Any") => {
                    self.annotation_names.push((
                        bound.to_owned(),
                        self.scope.clone(),
                        self.body_range,
                    ));
                }
                ("typing" | "typing_extensions", "Literal") if self.depth == 0 => {
                    self.literal.insert(bound.to_owned());
                }
                ("typing" | "typing_extensions", "Annotated") if self.depth == 0 => {
                    self.annotated.insert(bound.to_owned());
                }
                ("typing" | "typing_extensions", "cast") => {
                    self.cast.insert(bound.to_owned());
                    self.callable_names.push((
                        bound.to_owned(),
                        Construct::Cast,
                        self.scope.clone(),
                        self.body_range,
                    ));
                }
                ("typing" | "typing_extensions", "*") => {
                    self.typing_star.get_or_insert(at);
                    if module == "typing" && self.depth == 0 {
                        self.annotation_star = true;
                    }
                }
                ("importlib", "import_module" | "__import__") => {
                    self.loaders.insert(bound.to_owned());
                    self.callable_names.push((
                        bound.to_owned(),
                        Construct::DynamicImport,
                        self.scope.clone(),
                        self.body_range,
                    ));
                }
                ("importlib", "*") => {
                    self.importlib_star.get_or_insert(at);
                }
                ("builtins", name) => {
                    self.builtins.get_or_insert(at);
                    let construct = if name == "__import__" {
                        Some(Construct::DynamicImport)
                    } else {
                        builtin_construct(name)
                    };
                    if let Some(construct) = construct {
                        self.callable_names.push((
                            bound.to_owned(),
                            construct,
                            self.scope.clone(),
                            self.body_range,
                        ));
                    }
                }
                _ => {}
            }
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
        match stmt {
            Stmt::Import(node) => {
                for alias in &node.names {
                    let name = alias.asname.as_ref().unwrap_or(&alias.name).as_str();
                    if alias.name.as_str() == "builtins" && unique.contains(name) {
                        builtin_modules.insert(name.to_owned());
                    }
                }
            }
            _ => {}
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
