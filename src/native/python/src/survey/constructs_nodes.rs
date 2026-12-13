// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Reads syntax nodes for construct sites and hidden uses.

use archkeel_facts::data::PlainConstructData;
use archkeel_facts::sections::SignalFact;
use archkeel_facts::vocab::Signal;
use archkeel_facts::ConstructFact;
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{ExceptHandler, Expr, Pattern, Stmt};
use ruff_text_size::{Ranged, TextRange};
use std::collections::HashSet;

use super::super::binders::Binders;
use super::super::support::Construct;
use super::aliases::{builtin_construct, named_calls, Aliases};
use super::ignores;
use super::records::{Findings, Records};
use super::walk::Walk;
use crate::module::{EvidenceMap, Module};
use crate::survey::module_scopes::Scope;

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
        dispatch_tables: HashSet::new(),
        dispatch_results: HashSet::new(),
        dispatch_condition: None,
        dispatch_scopes: Vec::new(),
    };
    walk.rows.hide_by_import(&walk.aliases);
    for comment in crate::parse::comments(module.text()) {
        let text = module.text()[comment.clone()]
            .strip_prefix('#')
            .map(str::trim_start)
            .and_then(|text| text.strip_prefix("type:"))
            .map(str::trim_start);
        if text.is_some_and(|text| text != "ignore" && !text.starts_with("ignore[")) {
            let start = ruff_text_size::TextSize::try_from(comment.start);
            let end = ruff_text_size::TextSize::try_from(comment.end);
            if let (Ok(start), Ok(end)) = (start, end) {
                walk.rows
                    .hide(Construct::AnyAnnotation, &TextRange::new(start, end));
            }
        }
    }
    walk.visit_body(&module.tree.body);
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

fn span(node: &impl Ranged) -> (usize, usize) {
    (node.start().to_usize(), node.end().to_usize())
}

impl<'a> Visitor<'a> for Walk<'_> {
    fn visit_type_param(&mut self, param: &'a ruff_python_ast::TypeParam) {
        for expr in crate::survey::annotation_forms::parameter_types(param) {
            self.annotation(expr);
            self.visit_expr(expr);
        }
    }

    fn visit_pattern(&mut self, pattern: &'a Pattern) {
        match pattern {
            Pattern::MatchValue(node) => self.value_pattern(&node.value),
            Pattern::MatchMapping(node) => {
                for key in &node.keys {
                    self.value_pattern(key);
                }
            }
            _ => {}
        }
        visitor::walk_pattern(self, pattern);
    }

    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        self.dictionary_dispatch(stmt);
        let prior_condition = if let Stmt::If(node) = stmt {
            self.dispatch_condition.replace((node.test.range(), false))
        } else {
            None
        };
        if matches!(stmt, Stmt::Assert(_)) {
            self.rows.record(
                stmt,
                "assert_statement",
                "assert",
                ConstructFact::AssertStatement(PlainConstructData {
                    construct: "assert".to_owned(),
                    owner: self.rows.owner.clone(),
                }),
            );
        }
        let name = match stmt {
            Stmt::ClassDef(node) => Some(node.name.as_str()),
            _ => None,
        };
        let length = self.rows.owner.len();
        if let Some(name) = name {
            self.rows.owner.push('.');
            self.rows.owner.push_str(name);
        }
        match stmt {
            Stmt::TypeAlias(node) => self.type_alias(&node.name, &node.value),
            Stmt::Expr(node) if ignores::supported_call(&node.value) => self.type_ignore(stmt),
            Stmt::Assign(_) | Stmt::Return(_) => self.type_ignore(stmt),
            Stmt::AnnAssign(node) => {
                self.type_ignore(stmt);
                self.annotation(&node.annotation);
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
            _ => visitor::walk_stmt(self, stmt),
        }
        if let Stmt::If(node) = stmt {
            if self
                .dispatch_condition
                .take()
                .is_some_and(|(_, found)| found)
            {
                self.dictionary_site(node);
            }
            self.dispatch_condition = prior_condition;
        }
        self.rows.owner.truncate(length);
    }

    fn visit_except_handler(&mut self, handler: &'a ExceptHandler) {
        let ExceptHandler::ExceptHandler(node) = handler;
        let broad = node.type_.as_deref().is_none_or(|expr| self.broad(expr));
        if broad {
            let name = Construct::BroadExcept.word();
            self.rows.record(
                handler,
                name,
                name,
                ConstructFact::BroadExcept(self.rows.data(name)),
            );
        } else {
            self.rows.hide(Construct::BroadExcept, handler);
        }
        visitor::walk_except_handler(self, handler);
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        self.dictionary_observe(expr);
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
                self.dispatch_scopes.push(Scope::comprehension(generators));
                self.visit_expr(&first.target);
                first.ifs.iter().for_each(|test| self.visit_expr(test));
                rest.iter()
                    .for_each(|generator| self.visit_comprehension(generator));
                values
                    .into_iter()
                    .flatten()
                    .for_each(|value| self.visit_expr(value));
                self.dispatch_scopes.pop();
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
            self.visit_expr(&lambda.body);
            self.rows.owner.truncate(length);
        } else {
            visitor::walk_expr(self, expr);
        }
    }
}

impl Walk<'_> {
    fn function(&mut self, node: &ruff_python_ast::StmtFunctionDef) {
        // Decorators and parameter defaults execute in the enclosing scope.
        node.decorator_list
            .iter()
            .for_each(|item| self.visit_decorator(item));
        self.visit_parameters(&node.parameters);
        if let Some(annotation) = &node.returns {
            self.visit_annotation(annotation);
        }
        self.rows.owner.push('.');
        self.rows.owner.push_str(node.name.as_str());
        if let Some(params) = &node.type_params {
            self.visit_type_params(params);
        }
        if let Some(annotation) = &node.returns {
            self.annotation(annotation);
        }
        // Annotation signals belong to the signature. The expressions above execute outside it.
        for param in node.parameters.iter().map(|p| p.as_parameter()) {
            if let Some(annotation) = &param.annotation {
                let length = self.rows.owner.len();
                self.rows.owner.push(':');
                self.rows.owner.push_str(param.name.as_str());
                self.annotation(annotation);
                self.rows.owner.truncate(length);
            }
        }
        self.visit_body(&node.body);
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
        let result = self.annotation(value);
        if !result.found && !result.unread && self.rows.owner == self.rows.module.name {
            if let Expr::Name(name) = target {
                self.types
                    .checked
                    .insert(format!("{}.{}", self.rows.owner, name.id));
            }
        }
    }

    fn annotation(&mut self, annotation: &Expr) -> super::annotation::Result {
        let owner = self
            .rows
            .owner
            .split(':')
            .next()
            .unwrap_or(&self.rows.owner);
        let result = super::annotation::inspect(
            annotation,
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

    fn call(&mut self, expr: &Expr, call: &ruff_python_ast::ExprCall) {
        let imported = self.imported_callable(expr, call);
        if self.is_loader(call, imported) {
            self.consumed.insert(span(&*call.func));
            self.rows.signal(
                expr,
                "dynamic_import",
                "dynamic_import",
                SignalFact::DynamicImport(self.rows.call_data(&call.func, Signal::DynamicImport)),
            );
        }
        if self.is_cast(call, imported) {
            self.consumed.insert(span(&*call.func));
            self.rows.signal(
                expr,
                "cast_call",
                "cast",
                SignalFact::CastCall(self.rows.call_data(&call.func, Signal::CastCall)),
            );
        }
        let Some(builtin) = self
            .builtin_callee(call, imported)
            .filter(|construct| *construct != Construct::StringLiteralCompare)
        else {
            return;
        };
        self.consumed.insert(span(&*call.func));
        if matches!(
            builtin,
            Construct::Getattr | Construct::Setattr | Construct::Delattr
        ) {
            self.dunder_dict_argument(call);
        }
        self.builtin_site(expr, builtin);
    }

    fn builtin_site(&mut self, expr: &Expr, builtin: Construct) {
        match builtin {
            Construct::Vars => self.rows.record(
                expr,
                "vars_call",
                builtin.word(),
                ConstructFact::VarsCall(self.rows.data(builtin.word())),
            ),
            Construct::Getattr => self.rows.getattr(expr),
            Construct::Setattr => {
                self.rows.record(
                    expr,
                    "setattr_call",
                    builtin.word(),
                    ConstructFact::SetattrCall(self.rows.data(builtin.word())),
                );
            }
            Construct::Delattr => {
                self.rows.record(
                    expr,
                    "delattr_call",
                    builtin.word(),
                    ConstructFact::DelattrCall(self.rows.data(builtin.word())),
                );
            }
            Construct::Hasattr => self.rows.signal(
                expr,
                "hasattr_call",
                "hasattr",
                SignalFact::HasattrCall(self.rows.signal_data(Signal::HasattrCall, None)),
            ),
            Construct::Eval => self.rows.signal(
                expr,
                "eval_call",
                "eval",
                SignalFact::EvalCall(self.rows.signal_data(Signal::EvalCall, None)),
            ),
            Construct::Exec => self.rows.signal(
                expr,
                "exec_call",
                "exec",
                SignalFact::ExecCall(self.rows.signal_data(Signal::ExecCall, None)),
            ),
            _ => {}
        }
    }

    /// A name that is no callee of a recorded site. A form that binds the name again, or passes it
    /// as a value, can call it where the survey does not look (#1537).
    fn name(&mut self, expr: &Expr, id: &str) {
        if self.consumed.contains(&span(expr)) {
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
                self.consumed.insert(span(&*node.value));
            }
        }
        let attr = node.attr.as_str();
        if !self.consumed.contains(&span(expr)) {
            if attr == "cast" {
                self.rows.hide(Construct::Cast, expr);
            }
            if matches!(attr, "import_module" | "__import__") {
                self.rows.hide(Construct::DynamicImport, expr);
            }
        }
        if !self.consumed.contains(&span(expr)) {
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
