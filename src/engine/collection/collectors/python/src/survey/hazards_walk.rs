// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Walks the syntax of a module and records import hazards.

use std::collections::HashSet;
use std::mem::take;

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, ExprContext, Stmt};
use ruff_text_size::Ranged;

use crate::parse::Unread;

use super::super::annotation_forms::{arguments, type_alias, Arguments};
use super::super::hazards_names::{
    above, attribute_trojan_horse, first_hazard, hazard, module_hazard, BUILTIN_TROJAN_HORSES,
    DYNAMIC, IMPORT_FUNCTIONS, IMPORT_SYSTEM, TROJAN_HORSE_STRINGS,
};
use super::super::literal::Loader;
use super::super::module_scopes::{Kind, Scope};
use super::bind::imported;
use super::{annotation, comprehension, namespace, reexport, reflect, trojan_horse};

#[path = "hazards_walk_state.rs"]
mod state;
pub(super) use state::Walk;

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
                return self.push_from(id, kind, &origin, expr);
            }
            let value = self.bound.contains_key(id) && reexport::value(self.reexports, &origin);
            if above(&origin) || value {
                return self.push_from(id, DYNAMIC, &origin, expr);
            }
        }
    }

    /// The qualified name of a call that evaluates string annotations only when asked (AD-1176):
    /// `inspect.signature(f, eval_str=..)` with a keyword `eval_str` that is no literal `False`, or with
    /// a `**` expansion that can hold it, and the private `_evaluate` method of a `ForwardRef`. The
    /// other evaluators are hazard names (`hazards_names.rs`).
    fn evaluation(&self, call: &ruff_python_ast::ExprCall) -> Option<String> {
        let mut attributes = Vec::new();
        let mut base = &*call.func;
        while let Expr::Attribute(node) = base {
            attributes.push(node.attr.as_str());
            base = &node.value;
        }
        if attributes.first() == Some(&"_evaluate") {
            return Some("typing.ForwardRef._evaluate".to_owned());
        }
        let Expr::Name(root) = base else {
            return None;
        };
        let asked = call.arguments.keywords.iter().any(|k| match &k.arg {
            Some(arg) => {
                arg.as_str() == "eval_str"
                    && !matches!(&k.value, Expr::BooleanLiteral(b) if !b.value)
            }
            None => true,
        });
        attributes.reverse();
        let qualified = |origin: &String| {
            let parts = std::iter::once(origin.as_str()).chain(attributes.iter().copied());
            parts.collect::<Vec<_>>().join(".")
        };
        let found = self
            .origins(root.id.as_str())
            .iter()
            .map(qualified)
            .find(|n| n == "inspect.signature");
        found.filter(|_| asked)
    }

    fn call<'a>(&mut self, expr: &'a Expr, call: &'a ruff_python_ast::ExprCall) {
        let evaluates = self.evaluation(call);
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
            Some((loader, target)) => {
                self.add(super::LITERAL, &target, expr, None, Some(loader));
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
        self.proof.shadowed_typing = outer.0.shadowed_typing;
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
                return self.add(kind, name, expr, form, None);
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
                return self.push_from(id, kind, &name, expr);
            }
            let trojan_horse = dunder && (hazard(&origin).is_some() || above(&origin));
            if let Some((kind, name)) = first_hazard(origin.clone(), &attributes) {
                return self.push_from(id, kind, &name, expr);
            }
            if trojan_horse {
                // A dunder attribute of a trojan horse module, such as `sys.__getattribute__`.
                return self.push_from(id, DYNAMIC, &origin, expr);
            }
        }
        self.reexported(&attributes, expr);
    }
}

impl Walk<'_> {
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
        match stmt {
            Stmt::AnnAssign(node) if type_alias(&node.annotation, &self.loader_scopes) => {
                self.visit_expr(&node.target);
                self.visit_annotation(&node.annotation);
                node.value
                    .iter()
                    .for_each(|value| self.visit_annotation(value));
                return;
            }
            Stmt::AnnAssign(node) if !self.class_body && !self.locals.is_empty() => {
                self.visit_expr(&node.target);
                node.value.iter().for_each(|value| self.visit_expr(value));
                return;
            }
            Stmt::TypeAlias(node) => {
                self.visit_expr(&node.name);
                node.type_params
                    .iter()
                    .for_each(|params| self.visit_type_params(params));
                self.visit_annotation(&node.value);
                return;
            }
            _ => {}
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

    fn visit_type_param(&mut self, param: &'a ruff_python_ast::TypeParam) {
        for expr in crate::survey::annotation_forms::parameter_types(param) {
            self.visit_annotation(expr);
        }
    }

    fn visit_annotation(&mut self, expr: &'a Expr) {
        if let Expr::Name(name) = expr {
            let id = name.id.as_str();
            if !self.proof.shadowed_importlib
                && super::super::module_scopes::imports(
                    &self.loader_scopes,
                    id,
                    super::super::hazards_names::TRAVERSABLE,
                )
            {
                return;
            }
        }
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
            Expr::Subscript(node) if self.annotation && !self.proof.shadowed_typing => {
                self.visit_expr(&node.value);
                match arguments(node, &self.loader_scopes) {
                    Arguments::Types => self.visit_expr(&node.slice),
                    Arguments::Literal => {
                        self.annotation = false;
                        self.visit_expr(&node.slice);
                    }
                    Arguments::Annotated(first, metadata) => {
                        self.visit_expr(first);
                        self.annotation = false;
                        metadata
                            .iter()
                            .filter(|value| !matches!(value, Expr::StringLiteral(_)))
                            .for_each(|value| self.visit_expr(value));
                    }
                }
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
