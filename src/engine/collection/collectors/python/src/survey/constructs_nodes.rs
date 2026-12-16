// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Reads syntax nodes for construct sites and hidden uses.

use archkeel_facts::sections::SignalFact;
use archkeel_facts::vocab::Signal;
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{
    Comprehension, ElifElseClause, ExceptHandler, Expr, MatchCase, Pattern, Stmt,
};
use ruff_text_size::{Ranged, TextRange};
use std::collections::HashSet;

use super::super::binders::{handler_name, pattern_name, Binders};
use super::super::support::Construct;
use super::aliases::{builtin_construct, named_calls, Aliases};
use super::annotation::Position;
use super::ignores;
use super::records::{Findings, Records};
use super::walk::Walk;
use crate::module::{EvidenceMap, Module};
use crate::survey::module_scopes::{Kind, Scope};

#[path = "constructs_calls.rs"]
mod calls;
#[path = "constructs_comparisons.rs"]
mod comparisons;

pub(super) fn one(
    module: &Module,
    binders: &Binders,
    types: super::annotation::Types<'_>,
    evidence: &mut EvidenceMap,
) -> Findings {
    let mut walk = Walk {
        rows: Records::new(module, evidence),
        binders,
        types,
        calls: named_calls(module, binders),
        aliases: Aliases::of(module),
        consumed: HashSet::new(),
        comments: ignores::Comments::new(module.text(), crate::parse::comments(module.text())),
        dispatch_bindings: Vec::new(),
        dispatch_condition: None,
        dispatch_scopes: Vec::new(),
    };
    walk.rows.hide_by_import(&walk.aliases);
    for comment in crate::parse::comments(module.text()) {
        let text = ignores::type_comment(&module.text()[comment.clone()]);
        if text.is_some_and(|text| text != "ignore" && !text.starts_with("ignore[")) {
            let start = ruff_text_size::TextSize::try_from(comment.start);
            let end = ruff_text_size::TextSize::try_from(comment.end);
            if let (Ok(start), Ok(end)) = (start, end) {
                walk.rows
                    .hide(Construct::AnyAnnotation, &TextRange::new(start, end));
            }
        }
    }
    let body = &module.tree.body;
    walk.enter_scope(Scope::of(Kind::Module, body, None), body);
    walk.visit_body(body);
    if !walk.comments.complete() {
        // A module of comments only has no statement: the comment range stands for the module.
        let at = module
            .tree
            .body
            .first()
            .map_or_else(|| TextRange::empty(0.into()), Ranged::range);
        walk.rows.hide(Construct::TypeIgnore, &at);
    }
    walk.rows.finish(walk.aliases.exports(module, binders))
}

impl<'a> Visitor<'a> for Walk<'_> {
    fn visit_type_params(&mut self, params: &'a ruff_python_ast::TypeParams) {
        self.enter_scope(Scope::type_parameters(params), &[]);
        visitor::walk_type_params(self, params);
    }

    fn visit_type_param(&mut self, param: &'a ruff_python_ast::TypeParam) {
        for expr in crate::survey::annotation_forms::parameter_types(param) {
            self.annotation(expr, Position::Value);
            self.visit_expr(expr);
        }
    }

    fn visit_pattern(&mut self, pattern: &'a Pattern) {
        match pattern {
            Pattern::MatchValue(node) => self.value_pattern(&node.value),
            Pattern::MatchMapping(node) => node.keys.iter().for_each(|key| self.value_pattern(key)),
            _ => {}
        }
        visitor::walk_pattern(self, pattern);
        if let Some(name) = pattern_name(pattern) {
            self.invalidate(name);
        }
    }

    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        let length = self.rows.owner.len();
        if let Stmt::ClassDef(node) = stmt {
            self.rows.owner.push('.');
            self.rows.owner.push_str(node.name.as_str());
        }
        match stmt {
            Stmt::Expr(node) if ignores::supported_call(&node.value) => self.type_ignore(stmt),
            Stmt::Assign(_) | Stmt::Return(_) => self.type_ignore(stmt),
            Stmt::AnnAssign(node) => {
                self.type_ignore(stmt);
                self.annotation(&node.annotation, Position::Annotation);
                if let Some(value) = node
                    .value
                    .as_deref()
                    .filter(|_| self.types.type_alias(&node.annotation, self.binders))
                {
                    self.type_alias(&node.target, value);
                }
            }
            _ => {}
        }
        match stmt {
            Stmt::FunctionDef(node) => self.function(node),
            Stmt::ClassDef(node) => {
                if let Some((scope, body)) = crate::survey::module_scopes::definition(self, stmt) {
                    self.enter_scope(scope, body);
                    self.visit_body(body);
                    self.leave_scope();
                }
                if node.type_params.is_some() {
                    self.leave_scope();
                }
            }
            Stmt::TypeAlias(node) => {
                self.type_alias(&node.name, &node.value);
                if let Some(params) = &node.type_params {
                    self.visit_type_params(params);
                    self.visit_expr(&node.value);
                    self.leave_scope();
                } else {
                    self.visit_expr(&node.value);
                }
                self.visit_expr(&node.name);
            }
            Stmt::If(node) => {
                self.branch(&node.test);
                self.visit_body(&node.body);
                for clause in &node.elif_else_clauses {
                    self.visit_elif_else_clause(clause);
                }
            }
            Stmt::While(node) => {
                self.branch(&node.test);
                self.visit_body(&node.body);
                self.visit_body(&node.orelse);
            }
            Stmt::Assert(node) => {
                self.rows.assertion(stmt);
                self.branch(&node.test);
                if let Some(msg) = &node.msg {
                    self.visit_expr(msg);
                }
            }
            // A bare annotation declares a local but does not replace its value.
            Stmt::AnnAssign(node) if node.value.is_none() && node.target.is_name_expr() => {
                self.visit_annotation(&node.annotation);
            }
            Stmt::Assign(_) | Stmt::AnnAssign(_) => self.visit_assignment(stmt),
            _ => visitor::walk_stmt(self, stmt),
        }
        self.rows.owner.truncate(length);
        self.bind_definition(stmt);
    }

    fn visit_elif_else_clause(&mut self, clause: &'a ElifElseClause) {
        if let Some(test) = &clause.test {
            self.branch(test);
        }
        self.visit_body(&clause.body);
    }

    fn visit_match_case(&mut self, case: &'a MatchCase) {
        self.visit_pattern(&case.pattern);
        if let Some(guard) = &case.guard {
            self.branch(guard);
        }
        self.visit_body(&case.body);
    }

    fn visit_comprehension(&mut self, node: &'a Comprehension) {
        self.visit_expr(&node.iter);
        self.visit_expr(&node.target);
        node.ifs.iter().for_each(|test| self.branch(test));
    }

    fn visit_except_handler(&mut self, handler: &'a ExceptHandler) {
        let ExceptHandler::ExceptHandler(node) = handler;
        let broad = node.type_.as_deref().is_none_or(|expr| self.broad(expr));
        self.rows.exception(handler, broad);
        if let Some(expr) = &node.type_ {
            self.visit_expr(expr);
        }
        if let Some(name) = handler_name(handler) {
            self.invalidate(name);
        }
        self.visit_body(&node.body);
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        self.dictionary_observe(expr);
        if let Expr::BoolOp(node) = expr {
            self.short_circuit(&node.values);
            return;
        }
        if let Expr::If(node) = expr {
            self.branch(&node.test);
            self.visit_expr(&node.body);
            self.visit_expr(&node.orelse);
            return;
        }
        let comprehension = match expr {
            Expr::ListComp(node) => Some((node.generators.as_slice(), [Some(&*node.elt), None])),
            Expr::SetComp(node) => Some((node.generators.as_slice(), [Some(&*node.elt), None])),
            Expr::Generator(node) => Some((node.generators.as_slice(), [Some(&*node.elt), None])),
            Expr::DictComp(node) => Some((
                &node.generators[..],
                [node.key.as_deref(), Some(&*node.value)],
            )),
            _ => None,
        };
        if let Some((generators, values)) = comprehension {
            if let Some((first, rest)) = generators.split_first() {
                self.visit_expr(&first.iter);
                self.enter_scope(Scope::comprehension(generators), &[]);
                self.visit_expr(&first.target);
                first.ifs.iter().for_each(|test| self.branch(test));
                rest.iter()
                    .for_each(|generator| self.visit_comprehension(generator));
                values
                    .into_iter()
                    .flatten()
                    .for_each(|value| self.visit_expr(value));
                self.leave_scope();
            }
            return;
        }
        match expr {
            Expr::Name(name) => self.name(expr, name.id.as_str()),
            Expr::Attribute(node) => self.attribute(expr, node),
            _ => {}
        }
        if let Expr::Call(call) = expr {
            self.dictionary_call(expr, call);
            self.call(expr, call);
        }
        if let Expr::Compare(node) = expr {
            self.comparison(node);
        }
        if let Expr::Attribute(node) = expr {
            if self.aliases.comparison_attribute(node) {
                self.rows.hide(Construct::StringLiteralCompare, expr);
            }
            if node.attr.as_str() == "__dict__" {
                self.rows.dunder_dict(&node.attr);
            }
        }
        if let Expr::Lambda(lambda) = expr {
            if let Some(params) = &lambda.parameters {
                self.visit_parameters(params);
            }
            let length = self.rows.owner.len();
            self.rows.owner.push_str(".<lambda>");
            self.enter_scope(
                Scope::lambda(lambda.parameters.as_deref(), &lambda.body),
                &[],
            );
            let prior = self.dispatch_condition.take();
            self.visit_expr(&lambda.body);
            self.dispatch_condition = prior;
            self.leave_scope();
            self.rows.owner.truncate(length);
        } else {
            visitor::walk_expr(self, expr);
        }
    }
}

impl Walk<'_> {
    fn visit_assignment(&mut self, stmt: &Stmt) {
        let Some((targets, value)) = comparisons::assignment(stmt) else {
            return visitor::walk_stmt(self, stmt);
        };
        let binding = self.binding(value);
        if self.rebinding_call(targets, value) {
            self.branch(value);
            if let Stmt::AnnAssign(node) = stmt {
                self.visit_annotation(&node.annotation);
            }
            targets.iter().for_each(|target| self.visit_expr(target));
        } else {
            visitor::walk_stmt(self, stmt);
        }
        self.bind_targets(targets, binding);
    }

    fn short_circuit(&mut self, values: &[Expr]) {
        if let Some((last, tests)) = values.split_last() {
            tests.iter().for_each(|test| self.branch(test));
            if self.dispatch_condition.is_some() {
                self.branch(last);
            } else {
                self.visit_expr(last);
            }
        }
    }

    fn branch(&mut self, expr: &Expr) {
        let prior = self.dispatch_condition.replace(false);
        self.visit_expr(expr);
        if self.dispatch_condition == Some(true) {
            self.dictionary_site(expr);
        }
        self.dispatch_condition = prior;
    }

    fn function(&mut self, node: &ruff_python_ast::StmtFunctionDef) {
        // Decorators execute outside the type parameter scope.
        for item in &node.decorator_list {
            self.visit_decorator(item);
        }
        if let Some(params) = &node.type_params {
            self.enter_scope(Scope::type_parameters(params), &[]);
        }
        self.visit_parameters(&node.parameters);
        if let Some(annotation) = &node.returns {
            self.visit_annotation(annotation);
        }
        self.rows.owner.push('.');
        self.rows.owner.push_str(node.name.as_str());
        if let Some(params) = &node.type_params {
            visitor::walk_type_params(self, params);
        }
        if let Some(annotation) = &node.returns {
            self.annotation(annotation, Position::Annotation);
        }
        // Annotation signals belong to the signature. The expressions above execute outside it.
        for param in node.parameters.iter().map(|p| p.as_parameter()) {
            if let Some(annotation) = &param.annotation {
                let length = self.rows.owner.len();
                self.rows.owner.push(':');
                self.rows.owner.push_str(param.name.as_str());
                self.annotation(annotation, Position::Annotation);
                self.rows.owner.truncate(length);
            }
        }
        let scope = Scope::of(Kind::Function, &node.body, Some(&node.parameters));
        self.enter_scope(scope, &node.body);
        self.visit_body(&node.body);
        self.leave_scope();
        if node.type_params.is_some() {
            self.leave_scope();
        }
    }

    fn type_ignore(&mut self, stmt: &Stmt) {
        let start = stmt.start().to_usize();
        let end = stmt.end().to_usize();
        let location = self.rows.module.location(stmt);
        let Ok(column) = usize::try_from(location.column) else {
            return;
        };
        let Some((tag, text)) =
            self.comments
                .take(self.rows.module.text(), start - column, start, end, stmt)
        else {
            return;
        };
        let data = ignores::data(&self.rows.owner, location.line, tag, text);
        self.rows.signal(
            stmt,
            "type_ignore",
            "type_ignore",
            SignalFact::TypeIgnore(data),
        );
    }

    fn type_alias(&mut self, target: &Expr, value: &Expr) {
        let result = self.annotation(value, Position::Value);
        if !result.found && !result.unread && self.rows.owner == self.rows.module.name {
            if let Expr::Name(name) = target {
                self.types
                    .checked
                    .insert(format!("{}.{}", self.rows.owner, name.id));
            }
        }
    }

    fn annotation(&mut self, annotation: &Expr, position: Position) -> super::annotation::Result {
        let owner = self
            .rows
            .owner
            .split_once(':')
            .map_or(self.rows.owner.as_str(), |(name, _)| name);
        let result = super::annotation::inspect(
            (annotation, position),
            owner,
            &self.rows.module.name,
            &self.aliases,
            self.binders,
            &self.types,
        );
        if result.unread || self.types.shadows.typing() {
            self.rows.hide(Construct::AnyAnnotation, annotation);
        }
        if !result.found || self.types.shadows.typing() {
            return result;
        }
        let text =
            &self.rows.module.text()[annotation.start().to_usize()..annotation.end().to_usize()];
        self.rows.signal(
            annotation,
            "any_annotation",
            "any_annotation",
            SignalFact::AnyAnnotation(self.rows.signal_data(Signal::AnyAnnotation, Some(text))),
        );
        result
    }

    /// A name that is no callee of a recorded site. A form that binds the name again, or passes it
    /// as a value, can call it where the survey does not look (#1537).
    fn name(&mut self, expr: &Expr, id: &str) {
        if self.consumed.contains(&expr.range()) {
            return;
        }
        if let Some(construct) = builtin_construct(id) {
            self.rows.hide(construct, expr);
        }
        let aliases: Vec<_> = self
            .aliases
            .callable_names
            .iter()
            .filter_map(|(name, construct, _, _)| (name == id).then_some(*construct))
            .collect();
        for construct in aliases {
            self.rows.hide(construct, expr);
        }
        if id == "__dict__" {
            self.rows.hide(Construct::DunderDict, expr);
        }
        if matches!(id, "__import__" | "import_module")
            || self.aliases.loaders.contains(id)
            || self.aliases.importlib.contains(id)
        {
            self.rows.hide(Construct::DynamicImport, expr);
        }
        if id == "cast" || self.aliases.cast.contains(id) || self.aliases.typing.contains(id) {
            self.rows.hide(Construct::Cast, expr);
        }
    }

    /// An attribute that is no callee of a recorded site. `x.cast`, `x.import_module` and `x.getattr`
    /// name a function of a module that the survey does not follow.
    fn attribute(&mut self, expr: &Expr, node: &ruff_python_ast::ExprAttribute) {
        if let Expr::Name(base) = &*node.value {
            let id = base.id.as_str();
            let namespace = self.aliases.typing.contains(id) || self.aliases.importlib.contains(id);
            // A plain attribute names one function of the module. A dunder attribute (`__dict__`,
            // `__getattribute__`) reads the namespace by a name, so the module stays a hidden use.
            let dunder = node.attr.as_str().starts_with("__") && node.attr.as_str().ends_with("__");
            if namespace && !dunder {
                self.consumed.insert(node.value.range());
            }
        }
        let attr = node.attr.as_str();
        if !self.consumed.contains(&expr.range()) {
            if attr == "cast" {
                self.rows.hide(Construct::Cast, expr);
            }
            if matches!(attr, "import_module" | "__import__") {
                self.rows.hide(Construct::DynamicImport, expr);
            }
            if let Some(construct) = builtin_construct(attr) {
                self.rows.hide(construct, expr);
            }
        }
    }

    fn broad(&self, expr: &Expr) -> bool {
        match expr {
            Expr::Name(name) => {
                matches!(name.id.as_str(), "Exception" | "BaseException")
                    && self.binders.builtin_visible(name.id.as_str())
            }
            Expr::Tuple(tuple) => tuple.elts.iter().any(|item| self.broad(item)),
            _ => false,
        }
    }
}
