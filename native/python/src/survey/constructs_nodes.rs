// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Reads syntax nodes for construct sites and hidden uses.

use archkeel_facts::data::PlainConstructData;
use archkeel_facts::sections::SignalFact;
use archkeel_facts::vocab::{ConstructForm, Signal};
use archkeel_facts::ConstructFact;
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{CmpOp, ExceptHandler, Expr, Parameter, Stmt};
use ruff_text_size::{Ranged, TextRange};
use std::collections::HashSet;

use super::super::binders::{named_call, Binders};
use super::super::support::Construct;
use super::aliases::{builtin_construct, named_calls, Aliases, NamedCalls};
use super::ignores;
use super::records::{Findings, Records};
use crate::module::{EvidenceMap, Module};

pub(super) fn one(
    module: &Module,
    binders: &Binders,
    typing_shadowed: bool,
    evidence: &mut EvidenceMap,
) -> Findings {
    let mut walk = Walk {
        rows: Records::new(module, evidence),
        binders,
        typing_shadowed,
        calls: named_calls(module, binders),
        aliases: Aliases::of(module),
        consumed: HashSet::new(),
        comments: ignores::Comments::new(module.text(), crate::parse::comments(module.text())),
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

struct Walk<'a> {
    rows: Records<'a>,
    binders: &'a Binders,
    typing_shadowed: bool,
    calls: NamedCalls,
    aliases: Aliases,
    /// The callee of each recorded site has no hidden use (#1537).
    consumed: HashSet<(usize, usize)>,
    comments: ignores::Comments,
}

fn span(node: &impl Ranged) -> (usize, usize) {
    (node.start().to_usize(), node.end().to_usize())
}

impl<'a> Visitor<'a> for Walk<'_> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        if matches!(stmt, Stmt::Match(_)) {
            self.rows.support.downgrade(Construct::StringLiteralCompare);
        }
        if matches!(stmt, Stmt::Assert(_)) {
            let place = self.rows.module.location(stmt);
            let evidence = self.rows.module.evidence(self.rows.evidence, stmt);
            self.rows.record(
                place,
                evidence,
                "assert_statement",
                "assert",
                ConstructFact::AssertStatement(PlainConstructData {
                    construct: "assert".to_owned(),
                    owner: self.rows.owner.clone(),
                }),
            );
        }
        let name = match stmt {
            Stmt::FunctionDef(node) => Some(node.name.as_str()),
            Stmt::ClassDef(node) => Some(node.name.as_str()),
            _ => None,
        };
        let length = self.rows.owner.len();
        if let Some(name) = name {
            self.rows.owner.push('.');
            self.rows.owner.push_str(name);
        }
        match stmt {
            Stmt::Expr(node) if ignores::supported_call(&node.value) => self.type_ignore(stmt),
            Stmt::Assign(_) | Stmt::Return(_) => self.type_ignore(stmt),
            Stmt::FunctionDef(node) => {
                if let Some(annotation) = &node.returns {
                    self.annotation(annotation);
                }
            }
            Stmt::AnnAssign(node) => {
                self.type_ignore(stmt);
                self.annotation(&node.annotation);
            }
            _ => {}
        }
        visitor::walk_stmt(self, stmt);
        self.rows.owner.truncate(length);
    }

    fn visit_parameter(&mut self, parameter: &'a Parameter) {
        if let Some(annotation) = &parameter.annotation {
            let length = self.rows.owner.len();
            self.rows.owner.push(':');
            self.rows.owner.push_str(parameter.name.as_str());
            self.annotation(annotation);
            self.rows.owner.truncate(length);
        }
        visitor::walk_parameter(self, parameter);
    }

    fn visit_except_handler(&mut self, handler: &'a ExceptHandler) {
        let ExceptHandler::ExceptHandler(node) = handler;
        let broad = node.type_.as_deref().is_none_or(|expr| self.broad(expr));
        if broad {
            self.rows.construct(
                handler,
                "broad_except",
                "broad_except",
                ConstructFact::BroadExcept,
            );
        } else {
            self.rows.hide(Construct::BroadExcept, handler);
        }
        visitor::walk_except_handler(self, handler);
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Name(name) => self.name(expr, name.id.as_str()),
            Expr::Attribute(node) => self.attribute(expr, node),
            _ => {}
        }
        if let Expr::Call(call) = expr {
            self.call(expr, call);
        }
        if let Expr::Compare(node) = expr {
            self.rows.support.downgrade(Construct::StringLiteralCompare);
            let literal =
                |value: &Expr| matches!(value, Expr::StringLiteral(_) | Expr::BytesLiteral(_));
            let found = node
                .ops
                .iter()
                .zip(node.operands.windows(2))
                .any(|(op, pair)| {
                    matches!(op, CmpOp::Eq | CmpOp::NotEq)
                        && (literal(&pair[0]) || literal(&pair[1]))
                });
            if found {
                let place = self.rows.module.location(expr);
                let evidence = self.rows.module.evidence(self.rows.evidence, expr);
                let mut data = self.rows.data("string_literal_compare");
                data.form = Some(ConstructForm::Compare);
                self.rows.record(
                    place,
                    evidence,
                    "string_literal_compare",
                    "string_literal_compare",
                    ConstructFact::StringLiteralCompare(data),
                );
            }
        }
        if let Expr::Attribute(node) = expr {
            if matches!(
                node.attr.as_str(),
                "startswith" | "endswith" | "__eq__" | "__ne__" | "__contains__"
            ) {
                self.rows.support.downgrade(Construct::StringLiteralCompare);
            }
            if node.attr.as_str() == "__dict__" {
                let place = self.rows.module.location(&node.attr);
                let evidence = self.rows.module.evidence(self.rows.evidence, &node.attr);
                self.rows.record(
                    place,
                    evidence,
                    "dunder_dict",
                    "dunder_dict",
                    ConstructFact::DunderDict(PlainConstructData {
                        construct: "dunder_dict".to_owned(),
                        owner: self.rows.owner.clone(),
                    }),
                );
            }
        }
        visitor::walk_expr(self, expr);
    }
}

impl Walk<'_> {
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

    fn annotation(&mut self, annotation: &Expr) {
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
        );
        if result.unread || self.typing_shadowed {
            self.rows.hide(Construct::AnyAnnotation, annotation);
        }
        if !result.found || self.typing_shadowed {
            return;
        }
        let text =
            &self.rows.module.text()[annotation.start().to_usize()..annotation.end().to_usize()];
        self.rows.signal(
            annotation,
            "any_annotation",
            "any_annotation",
            SignalFact::AnyAnnotation(self.rows.signal_data(Signal::AnyAnnotation, Some(text))),
        );
    }

    fn call(&mut self, expr: &Expr, call: &ruff_python_ast::ExprCall) {
        self.rows.support.downgrade(Construct::StringLiteralCompare);
        let imported = match &*call.func {
            Expr::Name(name) if self.binders.count(name.id.as_str()) == Some(1) => self
                .aliases
                .callable_names
                .iter()
                .find_map(|(id, construct, owner, body)| {
                    let visible = owner == &self.rows.module.name
                        || owner == &self.rows.owner
                            && body.is_some_and(|body| body.contains(expr.start()));
                    (id == name.id.as_str() && visible).then_some(*construct)
                }),
            _ => None,
        };
        let loader = matches!(&*call.func, Expr::Name(name)
            if name.id.as_str() == "__import__" && self.binders.builtin_visible("__import__"))
            || imported == Some(Construct::DynamicImport)
            || matches!(&*call.func, Expr::Attribute(attr)
                if attr.attr.as_str() == "__import__"
                    && matches!(&*attr.value, Expr::Name(base)
                        if self.calls.builtin_modules.contains(base.id.as_str())))
            || named_call(
                &call.func,
                &self.calls.loaders,
                &self.calls.importlibs,
                "import_module",
            );
        if loader {
            self.consumed.insert(span(&*call.func));
            self.rows.call_signal(
                expr,
                &call.func,
                "dynamic_import",
                "dynamic_import",
                Signal::DynamicImport,
                SignalFact::DynamicImport,
            );
        }
        if imported == Some(Construct::Cast)
            || named_call(
                &call.func,
                &self.calls.casts,
                &self.calls.typing_modules,
                "cast",
            )
        {
            self.consumed.insert(span(&*call.func));
            self.rows.call_signal(
                expr,
                &call.func,
                "cast_call",
                "cast",
                Signal::CastCall,
                SignalFact::CastCall,
            );
        }
        let builtin = match &*call.func {
            Expr::Name(name) => imported.or_else(|| {
                self.binders
                    .builtin_visible(name.id.as_str())
                    .then(|| builtin_construct(name.id.as_str()))
                    .flatten()
            }),
            Expr::Attribute(attr) => match &*attr.value {
                Expr::Name(base) if self.calls.builtin_modules.contains(base.id.as_str()) => {
                    builtin_construct(attr.attr.as_str())
                }
                _ => None,
            },
            _ => None,
        };
        let Some(builtin) = builtin else {
            return;
        };
        self.consumed.insert(span(&*call.func));
        if matches!(
            builtin,
            Construct::Getattr | Construct::Setattr | Construct::Delattr
        ) {
            if let Some(Expr::StringLiteral(name)) = call.arguments.args.get(1) {
                if name.value.to_str() == "__dict__" {
                    let place = self.rows.module.location(name);
                    let evidence = self.rows.module.evidence(self.rows.evidence, name);
                    self.rows.record(
                        place,
                        evidence,
                        "dunder_dict",
                        "dunder_dict",
                        ConstructFact::DunderDict(PlainConstructData {
                            construct: "dunder_dict".to_owned(),
                            owner: self.rows.owner.clone(),
                        }),
                    );
                }
            }
        }
        match builtin {
            Construct::Vars => {
                self.rows
                    .construct(expr, "vars_call", "vars", ConstructFact::VarsCall)
            }
            Construct::Getattr => self.rows.getattr(expr),
            Construct::Setattr => {
                self.rows
                    .construct(expr, "setattr_call", "setattr", ConstructFact::SetattrCall);
            }
            Construct::Delattr => {
                self.rows
                    .construct(expr, "delattr_call", "delattr", ConstructFact::DelattrCall);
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
