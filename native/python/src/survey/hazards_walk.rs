// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Walks the syntax of a module and records import hazards.

use std::collections::{HashMap, HashSet};
use std::mem::take;

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, ExprContext, ModModule, Stmt};
use ruff_text_size::{Ranged, TextRange, TextSize};

use crate::parse::Unread;

use super::super::bound::Bound;
use super::super::hazards_names::{
    self as names, above, attribute_trojan_horse, first_hazard, hazard, module_hazard,
    BUILTIN_TROJAN_HORSES, DYNAMIC, IMPORT_FUNCTIONS, IMPORT_SYSTEM, LITERAL, TROJAN_HORSE_STRINGS,
};
use super::super::literal::{Loader, Proof};
use super::super::module_scopes::{Kind, Scope};
use super::bind::imported;
use super::reexport::Reexports;
use super::trojan_horse::Site;
use super::{annotation, bind, comprehension, namespace, reexport, reflect, trojan_horse};

pub(super) struct Walk<'r> {
    reexports: &'r Reexports,
    annotation: bool,
    strings: annotation::Strings,
    pub(super) found: Vec<Site>,
    bound: &'r HashMap<String, Vec<String>>,
    file_config_local_end: Option<TextSize>,
    uncertain_code: bool,
    class_body: bool,
    proof: Proof,
    loader_scopes: Vec<Scope>,
    // Class namespaces are skipped by nested function and comprehension lookups.
    locals: Vec<(HashSet<String>, HashSet<String>, bool)>,
    getattr_bound: bool,
    rebound_loaders: [(Loader, Option<TextSize>); Loader::ALL.len()],
    /// The names of the classes and functions that hold the walk, outermost first.
    scope: super::super::statement::ItemPath,
    /// The ranges of the calls that hold the walk, outermost first (AD-1480).
    calls: Vec<TextRange>,
    /// The ranges of the statements that hold the walk, outermost first (AD-1480).
    stmts: Vec<TextRange>,
    /// The names that the file assigns from `code` or from an attribute `code` (#1520).
    code_aliases: HashSet<String>,
}

impl Walk<'_> {
    fn lambda(&mut self, node: &ruff_python_ast::ExprLambda) {
        if let Some(parameters) = &node.parameters {
            self.visit_parameters(parameters);
        }
        self.locals.push((
            super::super::globals_locals::lambda_names(node),
            HashSet::new(),
            false,
        ));
        self.loader_scopes
            .push(Scope::lambda(node.parameters.as_deref(), &node.body));
        self.visit_expr(&node.body);
        self.loader_scopes.pop();
        self.locals.pop();
    }

    fn push(&mut self, kind: &'static str, detail: &str, node: &impl Ranged) {
        let trojan_horse = trojan_horse::form(kind, detail);
        self.add(kind, detail, node, trojan_horse);
    }

    fn push_text(&mut self, kind: &'static str, detail: &str, node: &impl Ranged) {
        self.add(kind, detail, node, None);
    }

    fn add(
        &mut self,
        kind: &'static str,
        detail: &str,
        node: &impl Ranged,
        trojan_horse: Option<archkeel_facts::data::TrojanHorseForm>,
    ) {
        let enclosing = self.calls.last().or(self.stmts.last()).copied();
        self.found.push(Site {
            kind,
            detail: detail.to_owned(),
            range: node.range(),
            statement: Some(enclosing.unwrap_or_else(|| node.range())),
            trojan_horse,
            scope: trojan_horse::Scope::Named(self.scope.snapshot()),
            binding: None,
            namespace: None,
        });
    }

    fn origins(&self, name: &str) -> Vec<String> {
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
    fn push_import(&mut self, kind: &'static str, name: &str, stmt: &Stmt) {
        self.push(kind, name, stmt);
        if let Some(site) = self.found.last_mut() {
            site.binding = bind::local_of(stmt, name);
        }
    }

    fn local(&self, id: &str) -> bool {
        names::local(self.bound, &self.locals, id)
    }

    /// `getattr(name, "attr")` and `getattr(name, "attr", default)` with a literal attribute that
    /// is no trojan horse string read the one attribute `name.attr` (AD-530). Other forms: as before.
    fn literal_getattr(&mut self, call: &ruff_python_ast::ExprCall) -> bool {
        let args = &call.arguments.args;
        let named = matches!(&*call.func, Expr::Name(f) if f.id.as_str() == "getattr");
        let (Some(Expr::Name(root)), Some(attribute)) = (args.first(), args.get(1)) else {
            return false;
        };
        if !named
            || !(2..=3).contains(&args.len())
            || !call.arguments.keywords.is_empty()
            || self.local("getattr")
            || self.getattr_bound
            || self.bound.contains_key("getattr")
        {
            return false;
        }
        let loader = Loader::ALL
            .into_iter()
            .find(|loader| self.loader_module(root.id.as_str(), *loader));
        let Expr::StringLiteral(attr) = attribute else {
            if let Some(loader) = loader {
                let qualified = format!("{}.{}", loader.module(), loader.member());
                self.push(DYNAMIC, &qualified, call);
            }
            return false;
        };
        let attribute = attr.value.to_str();
        let named_loader = loader.is_some_and(|loader| attribute == loader.member());
        if !named_loader
            && (TROJAN_HORSE_STRINGS.contains(&attribute) || comprehension::reflective(attribute))
        {
            return false;
        }
        let id = root.id.as_str();
        if !self.local(id) {
            let first = |origin: String| first_hazard(origin, &[attr.value.to_str()]);
            if let Some((kind, name)) = self.origins(id).into_iter().find_map(first) {
                self.push(kind, &name, call);
            }
        }
        args.iter().skip(2).for_each(|item| self.visit_expr(item));
        true
    }

    fn loader_module(&self, name: &str, loader: Loader) -> bool {
        !self.local(name)
            && self.origins(name).iter().any(|origin| {
                origin == loader.module()
                    || (loader == Loader::DunderImport && origin == "__builtins__")
            })
    }

    fn loader_attribute_without_origin(&self, base: &Expr, attribute: &str) -> bool {
        Loader::ALL.into_iter().any(|loader| {
            attribute == loader.member()
                && !matches!(base, Expr::Name(root) if self.loader_module(root.id.as_str(), loader))
        })
    }

    fn name(&mut self, id: &str, expr: &Expr) {
        if self.local(id) {
            return;
        }
        if BUILTIN_TROJAN_HORSES.contains(&id) || IMPORT_FUNCTIONS.contains(&id) {
            if self.rebound_loaders.iter().any(|(loader, end)| {
                id == loader.member() && end.is_some_and(|end| expr.range().start() >= end)
            }) {
                return self.push_text(DYNAMIC, id, expr);
            }
            return self.push(DYNAMIC, id, expr);
        }
        for origin in self.origins(id) {
            if let Some(kind) = hazard(&origin) {
                return self.push(kind, &origin, expr);
            }
            let value = self.bound.contains_key(id) && reexport::value(self.reexports, &origin);
            if above(&origin) || value {
                return self.push(DYNAMIC, &origin, expr);
            }
        }
    }

    fn call<'a>(&mut self, expr: &'a Expr, call: &'a ruff_python_ast::ExprCall) {
        let evaluates = annotation::evaluation(call, &|id| self.origins(id));
        evaluates
            .iter()
            .for_each(|name| self.push(DYNAMIC, name, expr));
        if self.proof.ambiguous(call, &self.loader_scopes) {
            self.push_text(
                DYNAMIC,
                "loader identity ambiguous: a scanned module has the name of the standard module",
                expr,
            );
        }
        match self.proof.target(call, &self.loader_scopes) {
            Some(target) => {
                self.push(LITERAL, &target, expr);
                if let Some(kind) = module_hazard(&target) {
                    self.push(kind, &target, expr);
                }
                for arg in &call.arguments.args {
                    self.visit_expr(arg);
                }
                for keyword in &call.arguments.keywords {
                    self.visit_expr(&keyword.value);
                }
            }
            None if !reflect::code(expr, self.bound) && self.literal_getattr(call) => {}
            None => {
                if matches!(&*call.func, Expr::Name(name)
                    if name.id.as_str() == "__import__" && self.local(name.id.as_str()))
                {
                    self.push_text(DYNAMIC, "__import__", expr);
                }
                if reflect::code(expr, self.bound) {
                    self.push(DYNAMIC, "code", expr);
                }
                let bare = matches!(&*call.func, Expr::Name(f) if f.id.as_str() == "vars");
                if bare && call.arguments.is_empty() {
                    self.push(DYNAMIC, "vars", expr);
                }
                let first = self.found.len();
                visitor::walk_expr(self, expr);
                if reflect::file_config_gap(&call.func, self.bound, self.file_config_local_end)
                    && !self.found[first..]
                        .iter()
                        .any(|site| site.range == call.func.range())
                {
                    self.push_text(
                        DYNAMIC,
                        "unresolved logging configuration call",
                        &*call.func,
                    );
                }
                let class = namespace::of(call, &|name| {
                    !self.local(name) && !self.bound.contains_key(name)
                });
                namespace::attach(&mut self.found[first..], call, class);
            }
        }
    }

    fn evaluated(&mut self, string: &ruff_python_ast::ExprStringLiteral) {
        let first = self.found.len();
        // The text runs in the global names of its module: no fact of the real tree applies to it.
        let outer = (take(&mut self.proof), take(&mut self.locals));
        match annotation::parsed(string) {
            Ok(code) => self.visit_expr(&code),
            // CPython can evaluate a text that the parser bound refuses: a gap, never nothing.
            Err(Unread::Bound) => self.push_text(DYNAMIC, "annotation", string),
            Err(Unread::Syntax) => {}
        }
        (self.proof, self.locals) = outer;
        for site in &mut self.found[first..] {
            // The text is the code of the site: an edit of it changes the hash (AD-1480).
            site.range = string.range();
            site.statement = site.statement.map(|_| string.range());
        }
    }

    fn reexported(&mut self, attributes: &[&str], expr: &Expr) {
        if let Some((kind, name)) = reexport::find(self.reexports, attributes) {
            self.push(kind, &name, expr);
        }
    }

    /// An attribute chain `base.a.b`: the first hazard on it, or a module above a hazard as
    /// the value of the whole chain.
    fn chain(&mut self, expr: &Expr) {
        let mut attributes = Vec::new();
        let mut base = expr;
        while let Expr::Attribute(node) = base {
            attributes.push(node.attr.as_str());
            base = &node.value;
        }
        attributes.reverse();
        let store = matches!(expr, Expr::Attribute(node) if node.ctx != ExprContext::Load);
        let trojan_horse_at = attributes
            .iter()
            .enumerate()
            .find(|(at, _)| attribute_trojan_horse(&attributes, *at));
        if let Some((_, name)) = trojan_horse_at {
            let state = ["meta_path", "path_hooks", "path_importer_cache", "__path__"];
            let kind = if state.contains(name) {
                IMPORT_SYSTEM
            } else {
                DYNAMIC
            };
            if *name != "__path__" || store {
                let form = (!self.loader_attribute_without_origin(base, name))
                    .then(|| trojan_horse::form(kind, name))
                    .flatten();
                return self.add(kind, name, expr, form);
            }
        }
        if attributes.contains(&"code") && reflect::module(base, self.bound) {
            return self.push(DYNAMIC, "code", expr);
        }
        if reflect::runner(base, &attributes, &self.code_aliases) {
            return self.push(DYNAMIC, "code", expr);
        }
        let Expr::Name(root) = base else {
            self.reexported(&attributes, expr);
            return self.visit_expr(base);
        };
        let id = root.id.as_str();
        if self.local(id) {
            self.reexported(&attributes, expr);
            return;
        }
        if BUILTIN_TROJAN_HORSES.contains(&id) || IMPORT_FUNCTIONS.contains(&id) {
            return self.push(DYNAMIC, id, expr);
        }
        let dunder = attributes
            .iter()
            .any(|a| a.starts_with("__") && a.ends_with("__"));
        for origin in self.origins(id) {
            let hit = reexport::find_from(self.reexports, self.bound.get(id), &origin, &attributes);
            if let Some((kind, name)) = hit {
                return self.push(kind, &name, expr);
            }
            let trojan_horse = dunder && (hazard(&origin).is_some() || above(&origin));
            if let Some((kind, name)) = first_hazard(origin.clone(), &attributes) {
                return self.push(kind, &name, expr);
            }
            if trojan_horse {
                // A dunder attribute of a trojan horse module, such as `sys.__getattribute__`.
                return self.push(DYNAMIC, &origin, expr);
            }
        }
        self.reexported(&attributes, expr);
    }
}

impl<'r> Walk<'r> {
    pub(super) fn new(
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
            reexports,
            annotation: false,
            strings: annotation::Strings::of(tree),
        }
    }

    fn statement(&mut self, stmt: &Stmt) {
        if annotation::writes_annotations(stmt) {
            self.push_text(DYNAMIC, "__annotations__", stmt);
        }
        if matches!(stmt, Stmt::ImportFrom(node)
            if node.level > 0 && node.names.iter().any(|alias| alias.name.as_str() == "code"))
        {
            self.push(DYNAMIC, "code", stmt);
        }
        for name in imported(stmt) {
            if name.ends_with(".code") {
                self.push(DYNAMIC, &name, stmt);
            } else if let Some(kind) = hazard(&name) {
                self.push_import(kind, &name, stmt);
            }
        }
        let previous = self.class_body;
        if let Stmt::FunctionDef(node) = stmt {
            node.decorator_list
                .iter()
                .for_each(|item| self.visit_decorator(item));
            if let Some(params) = &node.type_params {
                self.visit_type_params(params);
            }
            self.visit_parameters(&node.parameters);
            node.returns.iter().for_each(|r| self.visit_annotation(r));
            self.class_body = false;
            let (locals, globals) = super::super::globals_locals::local_scope(node);
            self.locals.push((locals, globals, false));
            self.loader_scopes.push(Scope::of(
                Kind::Function,
                &node.body,
                Some(&node.parameters),
            ));
            self.scope.enter(stmt);
            self.visit_body(&node.body);
            self.scope.leave();
            self.locals.pop();
            self.loader_scopes.pop();
            self.class_body = previous;
            return;
        }
        if let Stmt::ClassDef(node) = stmt {
            self.class_body = true;
            node.decorator_list
                .iter()
                .for_each(|item| self.visit_decorator(item));
            if let Some(params) = &node.type_params {
                self.visit_type_params(params);
            }
            node.arguments
                .iter()
                .for_each(|item| self.visit_arguments(item));
            self.locals.push((
                HashSet::new(),
                super::super::globals_locals::class_blockers(&node.body),
                true,
            ));
            self.loader_scopes
                .push(Scope::of(Kind::Class, &node.body, None));
            self.scope.enter(stmt);
            self.visit_body(&node.body);
            self.scope.leave();
            self.locals.pop();
            self.loader_scopes.pop();
            self.class_body = previous;
            return;
        }
        if let Stmt::AnnAssign(node) = stmt {
            if !self.class_body && !self.locals.is_empty() {
                self.visit_expr(&node.target);
                node.value.iter().for_each(|value| self.visit_expr(value));
                return;
            }
        }
        visitor::walk_stmt(self, stmt);
        self.class_body = previous;
    }
}

impl<'a> Visitor<'a> for Walk<'_> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        self.stmts.push(stmt.range());
        self.statement(stmt);
        self.stmts.pop();
    }

    fn visit_annotation(&mut self, expr: &'a Expr) {
        let outer = std::mem::replace(&mut self.annotation, true);
        self.visit_expr(expr);
        self.annotation = outer;
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        match annotation::evaluated(expr, self.annotation, &self.strings) {
            annotation::Text::None => {}
            annotation::Text::Literal(text) => self.evaluated(text),
            annotation::Text::Held(texts) => texts.iter().for_each(|text| self.evaluated(text)),
            annotation::Text::Opaque => self.push_text(DYNAMIC, "annotation", expr),
        }
        if let Some((first, rest, targets, values)) = comprehension::parts(expr) {
            self.visit_expr(&first.iter);
            self.locals.push((targets, HashSet::new(), false));
            self.loader_scopes
                .push(Scope::comprehension(std::iter::once(first).chain(rest)));
            self.visit_expr(&first.target);
            first.ifs.iter().for_each(|test| self.visit_expr(test));
            rest.iter().for_each(|item| self.visit_comprehension(item));
            values.into_iter().for_each(|value| self.visit_expr(value));
            self.locals.pop();
            self.loader_scopes.pop();
            return;
        }
        match expr {
            Expr::Lambda(node) => self.lambda(node),
            Expr::Call(call) => {
                self.calls.push(call.range());
                self.call(expr, call);
                self.calls.pop();
            }
            Expr::Subscript(_) if reflect::code(expr, self.bound) => {
                self.push(DYNAMIC, "code", expr);
                visitor::walk_expr(self, expr);
            }
            Expr::Attribute(_) => self.chain(expr),
            Expr::Subscript(node) if self.annotation && annotation::literal(&node.value) => {
                self.visit_expr(&node.value);
                self.annotation = false;
                self.visit_expr(&node.slice);
                self.annotation = true;
            }
            Expr::StringLiteral(node) if TROJAN_HORSE_STRINGS.contains(&node.value.to_str()) => {
                self.push_text(DYNAMIC, node.value.to_str(), expr);
            }
            Expr::Name(node) if node.id.as_str() == "__path__" => {
                if node.ctx != ExprContext::Load {
                    self.push(IMPORT_SYSTEM, "__path__", expr);
                }
            }
            Expr::Name(node) if node.ctx == ExprContext::Load => self.name(node.id.as_str(), expr),
            _ => visitor::walk_expr(self, expr),
        }
    }
}
