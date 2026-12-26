// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Receivers whose value can have another type than Pyrefly names.
//!
//! Pyrefly reads a member of the declared type. It does not report that a variable with a declared
//! type gets a second value, or that a type of a union is not resolved. The symbols are those of
//! Pyrefly, so scopes, closures and imports need no own rule.

use std::collections::HashSet;

use ruff_python_ast::helpers::any_over_expr;
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Comprehension, Expr, ExprContext, Operator, Pattern, Stmt, StmtFunctionDef};
use ruff_python_parser::parse_expression;
use ruff_text_size::{Ranged, TextRange};

use super::scip::{Document, Symbol};
use super::{anchor, Anchor};
use crate::module::Module;
use crate::survey::binders::pattern_name;
use crate::survey::declared::found::place;

const UNIONS: [&str; 2] = ["typing.Union", "typing.Optional"];

/// The names of the member reads and calls on such a receiver.
pub(super) fn open_members<'a>(documents: &[(&'a Module, Document<'_>)]) -> HashSet<Anchor<'a>> {
    let mut values = Values::default();
    for (module, doc) in documents {
        let places = Places::of(module, doc, |_| true);
        Flow {
            places: &places,
            values: &mut values,
            function: None,
            subject: Vec::new(),
        }
        .visit_body(&module.tree.body);
    }
    let open = values.open();
    let mut found = HashSet::new();
    for (module, doc) in documents {
        let places = Places::of(module, doc, |symbol| open.contains(&symbol));
        if !places.0.is_empty() {
            let mut members = Members {
                rel: &module.rel,
                places: &places,
                found: &mut found,
            };
            members.visit_body(&module.tree.body);
        }
    }
    found
}

/// The symbols of one document in source order.
struct Places<'i>(Vec<(usize, usize, Symbol<'i>)>);

impl<'i> Places<'i> {
    fn of(module: &Module, doc: &Document<'i>, wanted: impl Fn(Symbol<'i>) -> bool) -> Self {
        let mut rows: Vec<_> = doc
            .occurrences()
            .filter(|occurrence| wanted(occurrence.symbol))
            .filter_map(|occurrence| {
                let (_, start, end) = anchor(module, &occurrence)?;
                Some((start, end, occurrence.symbol))
            })
            .collect();
        rows.sort_unstable_by_key(|(start, end, _)| (*start, *end));
        Self(rows)
    }

    fn at(&self, range: TextRange) -> impl Iterator<Item = Symbol<'i>> + '_ {
        let key = (range.start().to_usize(), range.end().to_usize());
        let first = self
            .0
            .partition_point(|(start, end, _)| (*start, *end) < key);
        self.0[first..]
            .iter()
            .take_while(move |(start, end, _)| (*start, *end) == key)
            .map(|(_, _, symbol)| *symbol)
    }

    /// The symbols that give the value of `expr`. A call argument and a subscript key do not.
    fn sources(&self, expr: &Expr) -> Vec<Symbol<'i>> {
        let mut sources = Sources(self, Vec::new());
        sources.visit_expr(expr);
        sources.1
    }

    /// True when `annotation` holds a union with a type that is no class for Pyrefly.
    fn open_union(&self, annotation: &Expr) -> bool {
        any_over_expr(annotation, |part| match part {
            Expr::BinOp(node) if node.op == Operator::BitOr => {
                self.open_type(&node.left) || self.open_type(&node.right)
            }
            Expr::Subscript(node) if self.names_union(&node.value) => match &*node.slice {
                Expr::Tuple(types) => types.iter().any(|item| self.open_type(item)),
                item => self.open_type(item),
            },
            // Pyrefly gives no symbols inside a string.
            Expr::StringLiteral(text) => parse_expression(text.value.to_str())
                .is_ok_and(|parsed| any_over_expr(parsed.expr(), |part| part.is_bin_op_expr())),
            _ => false,
        })
    }

    fn names_union(&self, expr: &Expr) -> bool {
        self.type_name(expr).is_some_and(|range| {
            self.at(range)
                .filter_map(Symbol::qualified_name)
                .any(|name| UNIONS.contains(&name.as_str()))
        })
    }

    fn type_name(&self, expr: &Expr) -> Option<TextRange> {
        match expr {
            Expr::Name(name) => Some(name.range()),
            Expr::Attribute(node) => Some(node.attr.range()),
            _ => None,
        }
    }

    /// A part of a union that is neither a class nor a nested union.
    fn open_type(&self, part: &Expr) -> bool {
        match part {
            Expr::NoneLiteral(_) | Expr::BinOp(_) => false,
            Expr::Subscript(node) => !self.names_union(&node.value) && self.open_type(&node.value),
            _ => !self
                .type_name(part)
                .is_some_and(|range| self.at(range).any(Symbol::is_class)),
        }
    }
}

struct Sources<'p, 'i>(&'p Places<'i>, Vec<Symbol<'i>>);

impl<'a> Visitor<'a> for Sources<'_, '_> {
    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Name(name) => self.1.extend(self.0.at(name.range())),
            Expr::Attribute(node) => {
                self.1.extend(self.0.at(node.attr.range()));
                self.visit_expr(&node.value);
            }
            Expr::Call(call) => self.visit_expr(&call.func),
            Expr::Subscript(item) => self.visit_expr(&item.value),
            _ => visitor::walk_expr(self, expr),
        }
    }
}

/// Where the values of variables, fields and functions come from.
#[derive(Default)]
struct Values<'i> {
    declared: HashSet<Symbol<'i>>,
    stored: HashSet<Symbol<'i>>,
    open: HashSet<Symbol<'i>>,
    flows: Vec<(Symbol<'i>, Vec<Symbol<'i>>)>,
}

impl<'i> Values<'i> {
    fn open(mut self) -> HashSet<Symbol<'i>> {
        self.open
            .extend(self.declared.intersection(&self.stored).copied());
        let mut before = 0;
        while before < self.open.len() {
            before = self.open.len();
            let open = &self.open;
            let reached =
                |(_, from): &&(_, Vec<_>)| from.iter().any(|symbol| open.contains(symbol));
            let next: Vec<_> = self
                .flows
                .iter()
                .filter(reached)
                .map(|flow| flow.0)
                .collect();
            self.open.extend(next);
        }
        self.open
    }
}

struct Flow<'p, 'i> {
    places: &'p Places<'i>,
    values: &'p mut Values<'i>,
    function: Option<TextRange>,
    /// The sources of the subject of the match statement around a pattern.
    subject: Vec<Symbol<'i>>,
}

impl Flow<'_, '_> {
    fn declare(&mut self, name: TextRange, annotation: Option<&Expr>) {
        for symbol in self.places.at(name) {
            if !self.values.declared.insert(symbol) {
                self.values.stored.insert(symbol);
            }
        }
        if let Some(annotation) = annotation {
            self.annotate(name, annotation);
        }
    }

    fn signature(&mut self, node: &StmtFunctionDef) {
        for parameter in &*node.parameters {
            let annotation = parameter.annotation();
            if annotation.is_some() || parameter.default().is_some() {
                self.declare(parameter.name().range(), annotation);
            }
        }
        if let Some(returns) = &node.returns {
            self.annotate(node.name.range(), returns);
        }
    }

    fn annotate(&mut self, name: TextRange, annotation: &Expr) {
        if self.places.open_union(annotation) {
            self.values.open.extend(self.places.at(name));
        }
    }

    fn give(&mut self, name: TextRange, value: &Expr) {
        let sources = self.places.sources(value);
        if !sources.is_empty() {
            let targets = self.places.at(name);
            self.values
                .flows
                .extend(targets.map(|target| (target, sources.clone())));
        }
    }

    fn assign(&mut self, target: &Expr, value: &Expr) {
        match target {
            Expr::Name(name) => self.give(name.range(), value),
            Expr::Attribute(node) => self.give(node.attr.range(), value),
            Expr::Starred(item) => self.assign(&item.value, value),
            Expr::Tuple(items) => items.iter().for_each(|item| self.assign(item, value)),
            Expr::List(items) => items.iter().for_each(|item| self.assign(item, value)),
            _ => {}
        }
    }
}

impl<'a> Visitor<'a> for Flow<'_, '_> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        match stmt {
            Stmt::FunctionDef(node) => {
                self.signature(node);
                // The declared return type stands for the value at the caller.
                let own = node.returns.is_none().then(|| node.name.range());
                let outer = std::mem::replace(&mut self.function, own);
                visitor::walk_stmt(self, stmt);
                self.function = outer;
                return;
            }
            Stmt::Return(node) => {
                if let (Some(name), Some(value)) = (self.function, &node.value) {
                    self.give(name, value);
                }
            }
            Stmt::Assign(node) => {
                for target in &node.targets {
                    self.assign(target, &node.value);
                }
            }
            Stmt::AnnAssign(node) => {
                match &*node.target {
                    Expr::Name(name) => self.declare(name.range(), Some(&node.annotation)),
                    Expr::Attribute(field) => self.annotate(field.attr.range(), &node.annotation),
                    _ => {}
                }
                if let Some(value) = &node.value {
                    self.assign(&node.target, value);
                    self.visit_expr(value);
                }
                return;
            }
            Stmt::For(node) => self.assign(&node.target, &node.iter),
            Stmt::Match(node) => {
                let sources = self.places.sources(&node.subject);
                let outer = std::mem::replace(&mut self.subject, sources);
                visitor::walk_stmt(self, stmt);
                self.subject = outer;
                return;
            }
            _ => {}
        }
        visitor::walk_stmt(self, stmt);
    }

    fn visit_with_item(&mut self, item: &'a ruff_python_ast::WithItem) {
        if let Some(target) = &item.optional_vars {
            self.assign(target, &item.context_expr);
        }
        visitor::walk_with_item(self, item);
    }

    fn visit_comprehension(&mut self, node: &'a Comprehension) {
        self.assign(&node.target, &node.iter);
        visitor::walk_comprehension(self, node);
    }

    fn visit_pattern(&mut self, pattern: &'a Pattern) {
        if let Some(name) = pattern_name(pattern) {
            let symbols: Vec<_> = self.places.at(name.range()).collect();
            self.values.stored.extend(&symbols);
            let sources = &self.subject;
            let flows = symbols.into_iter().map(|symbol| (symbol, sources.clone()));
            self.values.flows.extend(flows);
        }
        visitor::walk_pattern(self, pattern);
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Named(node) => self.assign(&node.target, &node.value),
            Expr::Name(name) if !matches!(name.ctx, ExprContext::Load) => {
                self.values.stored.extend(self.places.at(name.range()));
            }
            _ => {}
        }
        visitor::walk_expr(self, expr);
    }
}

struct Members<'p, 'i, 'a> {
    rel: &'a str,
    places: &'p Places<'i>,
    found: &'p mut HashSet<Anchor<'a>>,
}

impl<'a> Visitor<'a> for Members<'_, '_, 'a> {
    fn visit_expr(&mut self, expr: &'a Expr) {
        if let Expr::Attribute(node) = expr {
            if !self.places.sources(&node.value).is_empty() {
                self.found.insert(place(self.rel, node.attr.range()));
            }
        }
        visitor::walk_expr(self, expr);
    }
}
