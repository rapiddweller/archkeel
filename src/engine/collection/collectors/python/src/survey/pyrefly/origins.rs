// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! What the source writes for each value: annotations, assignments, class checks and returns.

use std::collections::{HashMap, HashSet};

use ruff_python_ast::helpers::any_over_expr;
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{
    Comprehension, ExceptHandler, Expr, ExprCall, Operator, Pattern, Stmt, StmtFunctionDef,
};
use ruff_python_parser::parse_expression;
use ruff_text_size::{Ranged, TextRange};

use super::scip::{anchor, Document, Symbol};
use crate::module::Module;
use crate::survey::binders::{handler_name, pattern_name};

const UNIONS: [&str; 2] = ["typing.Union", "typing.Optional"];
const CLASS_CHECK: &str = "builtins.isinstance";

/// Where the type of one value comes from.
pub(super) struct Source<'i> {
    /// The steps of `Value`. `None`: a form that is not followed.
    pub(super) steps: Option<Vec<(Symbol<'i>, bool)>>,
    /// Each name in the expression.
    pub(super) names: Vec<Symbol<'i>>,
}

/// The symbols of one document in source order.
pub(super) struct Places<'i>(Vec<(usize, usize, Symbol<'i>)>);

impl<'i> Places<'i> {
    pub(super) fn of(module: &Module, doc: &Document<'i>) -> Self {
        let mut rows: Vec<_> = doc
            .occurrences()
            .filter_map(|occurrence| {
                let (_, start, end) = anchor(module, &occurrence)?;
                Some((start, end, occurrence.symbol))
            })
            .collect();
        rows.sort_unstable_by_key(|(start, end, _)| (*start, *end));
        Self(rows)
    }

    pub(super) fn at(&self, range: TextRange) -> Option<Symbol<'i>> {
        let key = (range.start().to_usize(), range.end().to_usize());
        let found = self
            .0
            .binary_search_by_key(&key, |(start, end, _)| (*start, *end));
        found.ok().map(|index| self.0[index].2)
    }

    /// The symbol of a name or of the last part of a path.
    pub(super) fn named(&self, expr: &Expr) -> Option<Symbol<'i>> {
        match expr {
            Expr::Name(name) => self.at(name.range()),
            Expr::Attribute(node) => self.at(node.attr.range()),
            _ => None,
        }
    }

    /// The symbols that give the value of `expr`, from the outside in. `None`: another form.
    pub(super) fn value(&self, expr: &Expr) -> Option<Value<'i>> {
        let mut steps = Vec::new();
        let mut several = false;
        let mut current = expr;
        loop {
            current = match current {
                Expr::Name(_) => {
                    steps.push((self.named(current)?, several));
                    return Some(Value(steps));
                }
                Expr::Attribute(node) => {
                    steps.push((self.named(current)?, several));
                    several = false;
                    &node.value
                }
                Expr::Call(call) => {
                    several = several_arguments(call);
                    &call.func
                }
                Expr::Subscript(node) => &node.value,
                Expr::Await(node) => &node.value,
                Expr::Named(node) => &node.value,
                Expr::StringLiteral(_) | Expr::FString(_) | Expr::BytesLiteral(_) => {
                    return Some(Value(steps));
                }
                // A display has one type. Its elements can have several.
                Expr::List(_)
                | Expr::Dict(_)
                | Expr::Set(_)
                | Expr::Tuple(_)
                | Expr::ListComp(_)
                | Expr::DictComp(_)
                | Expr::SetComp(_)
                    if std::ptr::eq(current, expr) =>
                {
                    return Some(Value(steps));
                }
                _ => return None,
            };
        }
    }

    /// Where the type of `expr` comes from: one source for each branch.
    pub(super) fn sources(&self, expr: &Expr) -> Vec<Source<'i>> {
        let branches = match expr {
            Expr::BoolOp(node) => node.values.iter().collect(),
            Expr::If(node) => vec![&*node.body, &*node.orelse],
            _ => return vec![self.source(expr)],
        };
        branches
            .into_iter()
            .flat_map(|branch| self.sources(branch))
            .collect()
    }

    fn source(&self, expr: &Expr) -> Source<'i> {
        let mut names = Vec::new();
        any_over_expr(expr, |part| {
            names.extend(self.named(part));
            false
        });
        let steps = self.value(expr).map(|Value(steps)| steps);
        Source { steps, names }
    }

    fn written_type(&self, annotation: &Expr) -> Type<'i> {
        let mut types = Types {
            places: self,
            found: Type::default(),
        };
        types.visit_expr(annotation);
        types.found
    }

    fn names_union(&self, expr: &Expr) -> bool {
        self.named(expr)
            .and_then(Symbol::qualified_name)
            .is_some_and(|name| UNIONS.contains(&name.as_str()))
    }
}

/// One argument selects a value, for example `m.get(key)`. A second one can be the value.
fn several_arguments(call: &ExprCall) -> bool {
    call.arguments.len() > 1 || call.arguments.args.iter().any(Expr::is_starred_expr)
}

/// The symbols of a value, each with "the call of it has several arguments".
pub(super) struct Value<'i>(pub(super) Vec<(Symbol<'i>, bool)>);

/// What an annotation writes.
#[derive(Default)]
pub(super) struct Type<'i> {
    pub(super) classes: Vec<Symbol<'i>>,
    /// The types of a union that are no class for Pyrefly.
    names: Vec<Symbol<'i>>,
    /// A union has more than one type besides `None`.
    pub(super) several: bool,
    /// A type of a union has no symbol, or is no class and no proven alias.
    pub(super) unresolved: bool,
}

struct Types<'p, 'i> {
    places: &'p Places<'i>,
    found: Type<'i>,
}

impl Types<'_, '_> {
    fn union<'e>(&mut self, parts: impl IntoIterator<Item = &'e Expr>) {
        let mut types = 0;
        for part in parts {
            let name = match part {
                Expr::NoneLiteral(_) => continue,
                Expr::Subscript(node) => &*node.value,
                _ => part,
            };
            types += 1;
            let nested = part.is_bin_op_expr() || self.places.names_union(name);
            let named = self.places.named(name);
            self.found.unresolved |= named.is_none() && !nested;
            let open = named.filter(|symbol| !symbol.is_class() && !nested);
            self.found.names.extend(open);
        }
        self.found.several |= types > 1;
    }
}

impl<'a> Visitor<'a> for Types<'_, '_> {
    fn visit_expr(&mut self, expr: &'a Expr) {
        self.found.classes.extend(self.places.named(expr));
        match expr {
            Expr::BinOp(node) if node.op == Operator::BitOr => {
                self.union([&*node.left, &*node.right]);
            }
            Expr::Subscript(node) if self.places.names_union(&node.value) => match &*node.slice {
                Expr::Tuple(types) => self.union(&types.elts),
                item => self.union([item]),
            },
            // Pyrefly gives no symbols inside a string.
            Expr::StringLiteral(text) => {
                let parsed = parse_expression(text.value.to_str());
                self.found.unresolved |= parsed.is_ok_and(|parsed| holds_union(parsed.expr()));
            }
            _ => {}
        }
        visitor::walk_expr(self, expr);
    }
}

fn holds_union(expr: &Expr) -> bool {
    any_over_expr(expr, |part| part.is_bin_op_expr())
}

/// What the source writes for one variable, field or function.
#[derive(Default)]
pub(super) struct Origin<'i> {
    pub(super) writes: usize,
    pub(super) declared: Option<Type<'i>>,
    pub(super) value: Option<Value<'i>>,
    /// Each written value, class check and `return`.
    pub(super) sources: Vec<Source<'i>>,
    /// The type that an annotated assignment gives to its name, for `Row: TypeAlias = ...`.
    alias: Option<Type<'i>>,
}

pub(super) type Origins<'i> = HashMap<Symbol<'i>, Origin<'i>>;

/// Put the types of each alias that FACTS prove into the written types that name it.
pub(super) fn follow_aliases(origins: &mut Origins<'_>, proven: &HashSet<&str>) {
    let mut aliases = HashMap::new();
    for (symbol, origin) in origins.iter_mut().filter(|(_, row)| row.writes == 1) {
        let name = symbol.qualified_name();
        let known = name.is_some_and(|name| proven.contains(name.as_str()));
        let alias = origin.alias.take().filter(|_| known);
        aliases.extend(alias.map(|alias| (*symbol, alias)));
    }
    let declared = origins.values_mut().filter_map(|row| row.declared.as_mut());
    for written in declared {
        let mut index = 0;
        while let Some(symbol) = written.classes.get(index) {
            index += 1;
            if let Some(alias) = aliases.get(symbol) {
                written.several |= alias.several;
                written.unresolved |= alias.unresolved;
                written.classes.extend(&alias.classes);
                written.names.extend(&alias.names);
            }
        }
        written.unresolved |= written.names.iter().any(|name| !aliases.contains_key(name));
    }
}

pub(super) struct Writes<'p, 'i> {
    pub(super) places: &'p Places<'i>,
    pub(super) origins: &'p mut Origins<'i>,
    /// The class whose body the walk reads.
    pub(super) class: Option<Symbol<'i>>,
    /// The enclosing function when no return type is written.
    pub(super) function: Option<Symbol<'i>>,
    /// The value that the enclosing `match` compares.
    pub(super) subject: Option<Symbol<'i>>,
}

impl<'i> Writes<'_, 'i> {
    fn write(&mut self, name: TextRange) {
        if let Some(symbol) = self.places.at(name) {
            self.origins.entry(symbol).or_default().writes += 1;
        }
    }

    fn declare(&mut self, name: TextRange, declared: Type<'i>) {
        if let Some(symbol) = self.places.at(name) {
            self.origins.entry(symbol).or_default().declared = Some(declared);
        }
    }

    fn give(&mut self, target: &Expr, value: &Expr) {
        let symbol = self.places.named(target);
        self.source(symbol, value);
        if let (Some(symbol), Some(value)) = (symbol, self.places.value(value)) {
            self.origins.entry(symbol).or_default().value = Some(value);
        }
    }

    fn source(&mut self, symbol: Option<Symbol<'i>>, value: &Expr) {
        if let Some(symbol) = symbol {
            let sources = self.places.sources(value);
            let origin = self.origins.entry(symbol).or_default();
            origin.sources.extend(sources);
        }
    }

    fn class_check(&mut self, call: &ExprCall) {
        if let [value, classes] = &*call.arguments.args {
            let check = self.places.named(&call.func);
            let name = check.and_then(Symbol::qualified_name);
            if name.as_deref() == Some(CLASS_CHECK) {
                self.source(self.places.named(value), classes);
            }
        }
    }

    fn signature(&mut self, node: &StmtFunctionDef, class: Option<Symbol<'i>>) {
        self.write(node.name.range());
        if let Some(returns) = &node.returns {
            self.declare(node.name.range(), self.places.written_type(returns));
        }
        // The first parameter of a method holds its class or an instance.
        let mut class = class;
        for parameter in &*node.parameters {
            let name = parameter.name().range();
            self.write(name);
            let own = class.take().map(|class| Type {
                classes: vec![class],
                ..Type::default()
            });
            let written = parameter.annotation();
            let written = written.map(|annotation| self.places.written_type(annotation));
            if let Some(declared) = written.or(own) {
                self.declare(name, declared);
            }
        }
    }
}

impl<'a> Visitor<'a> for Writes<'_, '_> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        let outer = (self.class, self.function, self.subject);
        match stmt {
            Stmt::ClassDef(node) => self.class = self.places.at(node.name.range()),
            Stmt::FunctionDef(node) => {
                self.class = None;
                self.signature(node, outer.0);
                let inferred = node.returns.is_none();
                self.function = inferred
                    .then(|| self.places.at(node.name.range()))
                    .flatten();
            }
            Stmt::Assign(node) => {
                for target in &node.targets {
                    self.give(target, &node.value);
                }
            }
            Stmt::AnnAssign(node) => {
                let name = match &*node.target {
                    Expr::Attribute(field) => field.attr.range(),
                    target => target.range(),
                };
                self.declare(name, self.places.written_type(&node.annotation));
                if let (Some(value), Some(symbol)) = (&node.value, self.places.at(name)) {
                    let mut alias = self.places.written_type(value);
                    // Pyrefly gives another alias in this value no name.
                    let mut parts = alias.classes.iter();
                    alias.unresolved |= parts.any(|part| part.qualified_name().is_none());
                    self.origins.entry(symbol).or_default().alias = Some(alias);
                }
            }
            Stmt::For(node) => self.give(&node.target, &node.iter),
            Stmt::Return(node) => {
                if let Some(value) = &node.value {
                    self.source(self.function, value);
                }
            }
            Stmt::Match(node) => self.subject = self.places.named(&node.subject),
            _ => {}
        }
        visitor::walk_stmt(self, stmt);
        (self.class, self.function, self.subject) = outer;
    }

    fn visit_comprehension(&mut self, node: &'a Comprehension) {
        self.give(&node.target, &node.iter);
        visitor::walk_comprehension(self, node);
    }

    fn visit_pattern(&mut self, pattern: &'a Pattern) {
        if let Some(name) = pattern_name(pattern) {
            self.write(name.range());
        }
        if let Pattern::MatchClass(node) = pattern {
            self.source(self.subject, &node.cls);
        }
        visitor::walk_pattern(self, pattern);
    }

    fn visit_except_handler(&mut self, handler: &'a ExceptHandler) {
        if let Some(name) = handler_name(handler) {
            self.write(name.range());
        }
        visitor::walk_except_handler(self, handler);
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Named(node) => self.give(&node.target, &node.value),
            Expr::Call(node) => self.class_check(node),
            Expr::Name(node) if !node.ctx.is_load() => self.write(node.range()),
            Expr::Attribute(node) if !node.ctx.is_load() => self.write(node.attr.range()),
            _ => {}
        }
        visitor::walk_expr(self, expr);
    }
}
