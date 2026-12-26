// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Traversal state and scope lookup helpers for the Python import-hazard walker.

use std::collections::{HashMap, HashSet};

use ruff_python_ast::{Expr, ModModule, Stmt};
use ruff_text_size::{Ranged, TextRange, TextSize};

use super::super::super::bound::Bound;
use super::super::super::bound_kind::Kind as BoundKind;
use super::super::super::hazards_names as names;
use super::super::super::literal::{Loader, Proof};
use super::super::super::module_scopes::{imports, Kind, Scope};
use super::super::reexport::Reexports;
use super::super::trojan_horse::Site;
use super::super::{annotation, bind, reflect, trojan_horse};

pub(in super::super) struct Walk<'r> {
    pub(super) reexports: &'r Reexports,
    pub(super) annotation: bool,
    /// Only the next expression is a type. Its children can contain data.
    pub(super) type_position: bool,
    pub(super) strings: annotation::Strings,
    pub(in super::super) found: Vec<Site>,
    pub(super) bound: &'r HashMap<String, Vec<String>>,
    pub(super) file_config_local_end: Option<TextSize>,
    pub(super) uncertain_code: bool,
    pub(super) class_body: bool,
    pub(super) proof: Proof,
    pub(super) loader_scopes: Vec<Scope>,
    // Class namespaces are skipped by nested function and comprehension lookups.
    pub(super) locals: Vec<(HashSet<String>, HashSet<String>, bool)>,
    pub(super) getattr_bound: bool,
    pub(super) rebound_loaders: [(Loader, Option<TextSize>); Loader::ALL.len()],
    /// The names of the classes and functions that hold the walk, outermost first.
    pub(super) scope: super::super::super::statement::ItemPath,
    /// The ranges of the calls that hold the walk, outermost first (AD-1480).
    pub(super) calls: Vec<TextRange>,
    /// The ranges of the statements that hold the walk, outermost first (AD-1480).
    pub(super) stmts: Vec<TextRange>,
    /// The names that the file assigns from `code` or from an attribute `code` (#1520).
    pub(super) code_aliases: HashSet<String>,
    /// The module-scope names that exactly one plain import binds (AD-3926).
    pub(super) unique_imports: HashSet<String>,
}

impl<'r> Walk<'r> {
    pub(in super::super) fn new(
        tree: &ModModule,
        proof: Proof,
        reexports: &'r Reexports,
        bound: &'r HashMap<String, Vec<String>>,
        module_bindings: &Bound,
    ) -> Self {
        Self {
            found: Vec::new(),
            bound,
            file_config_local_end: module_bindings
                .local_callable_end(&tree.body, names::FILE_CONFIG_MEMBER),
            uncertain_code: module_bindings.opaque || reflect::deleted_code(tree),
            class_body: false,
            proof,
            loader_scopes: vec![Scope::of(Kind::Module, &tree.body, None)],
            locals: Vec::new(),
            getattr_bound: !module_bindings.unbound("getattr"),
            rebound_loaders: Loader::ALL.map(|loader| {
                (
                    loader,
                    module_bindings.local_callable_end(&tree.body, loader.member()),
                )
            }),
            scope: Default::default(),
            calls: Vec::new(),
            stmts: Vec::new(),
            code_aliases: reflect::code_aliases(tree),
            unique_imports: module_bindings
                .names()
                .into_iter()
                .filter(|name| module_bindings.kind(name) == Some(BoundKind::Import))
                .collect(),
            reexports,
            annotation: false,
            type_position: false,
            strings: annotation::Strings::of(tree),
        }
    }

    pub(super) fn push(&mut self, kind: &'static str, detail: &str, node: &impl Ranged) {
        let trojan_horse = trojan_horse::form(kind, detail);
        self.add(kind, detail, node, trojan_horse, None);
    }

    pub(super) fn push_text(&mut self, kind: &'static str, detail: &str, node: &impl Ranged) {
        self.add(kind, detail, node, None, None);
    }

    pub(super) fn add(
        &mut self,
        kind: &'static str,
        detail: &str,
        node: &impl Ranged,
        trojan_horse: Option<archkeel_facts::data::TrojanHorseForm>,
        loader: Option<Loader>,
    ) {
        let enclosing = self.calls.last().or(self.stmts.last()).copied();
        self.found.push(Site {
            kind,
            loader,
            detail: detail.to_owned(),
            range: node.range(),
            statement: Some(enclosing.unwrap_or_else(|| node.range())),
            trojan_horse,
            scope: trojan_horse::Scope::Named(self.scope.snapshot()),
            binding: None,
            namespace: None,
            receiver_rebound: false,
        });
    }

    /// Push a site whose chain starts at the name `id`, and mark it (AD-3926).
    pub(super) fn push_from(
        &mut self,
        id: &str,
        kind: &'static str,
        detail: &str,
        node: &impl Ranged,
    ) {
        self.push(kind, detail, node);
        self.mark_receiver(id);
    }

    /// Mark the last site when its root name `id` is not one unique module-scope import, or when the
    /// lexical scope that owns it binds it by anything but imports of the same origin (AD-3926).
    /// A function that only re-imports the module keeps its clean witness.
    fn mark_receiver(&mut self, id: &str) {
        let unique = self.sole_import(id);
        if let Some(site) = self.found.last_mut() {
            site.receiver_rebound = !unique;
        }
    }

    /// One module-scope import binds `id`, and the lexical scope that owns it binds it by imports
    /// of one origin only: a local `import other as sys` or a class-body `sys = other` is no such
    /// binding (AD-3926).
    pub(super) fn sole_import(&self, id: &str) -> bool {
        let lexical = self
            .origins(id)
            .iter()
            .all(|origin| imports(&self.loader_scopes, id, origin));
        lexical && self.unique_imports.contains(id)
    }

    pub(super) fn origins(&self, name: &str) -> Vec<String> {
        if name == "code"
            && !self.uncertain_code
            && !self.class_body
            && !self.bound.contains_key(name)
        {
            return Vec::new();
        }
        self.bound
            .get(name)
            .cloned()
            .unwrap_or_else(|| vec![name.to_owned()])
    }

    pub(super) fn push_import(&mut self, kind: &'static str, name: &str, stmt: &Stmt) {
        self.push(kind, name, stmt);
        if let Some(site) = self.found.last_mut() {
            site.binding = bind::local_of(stmt, name);
        }
    }

    pub(super) fn local(&self, id: &str) -> bool {
        names::local(self.bound, &self.locals, id)
    }

    pub(super) fn loader_module(&self, name: &str, loader: Loader) -> bool {
        !self.local(name)
            && self.origins(name).iter().any(|origin| {
                origin == loader.module()
                    || (loader == Loader::DunderImport && origin == "__builtins__")
            })
    }

    pub(super) fn loader_attribute_without_origin(&self, base: &Expr, attribute: &str) -> bool {
        Loader::ALL.into_iter().any(|loader| {
            attribute == loader.member()
                && !matches!(base, Expr::Name(root) if self.loader_module(root.id.as_str(), loader))
        })
    }
}
