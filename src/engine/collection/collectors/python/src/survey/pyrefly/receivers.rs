// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Members whose receiver can have another type than the one that Pyrefly names.
//!
//! The SCIP index names one class for a member, also when the receiver has a union type, gets a
//! second value or has a type that is not resolved. A named member counts only when the receiver
//! has one written type, or when no other class of the project declares a member with that name.

use std::collections::{HashMap, HashSet};

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{
    Comprehension, ExceptHandler, Expr, ExprCall, Operator, Pattern, Stmt, StmtFunctionDef,
};
use ruff_python_parser::parse_expression;
use ruff_text_size::{Ranged, TextRange};

use super::scip::{Document, Symbol};
use super::{anchor, Anchor};
use crate::module::Module;
use crate::survey::binders::{handler_name, pattern_name};
use crate::survey::declared::found::place;

const UNIONS: [&str; 2] = ["typing.Union", "typing.Optional"];
const SUPER: &str = "builtins.super";
/// A longer chain of variables is not followed.
const CHAIN: usize = 8;

type Documents<'a, 'i> = [(&'a Module, Document<'i>)];
/// A read, the member that Pyrefly names there, and the written name.
type SharedRead<'a, 'i> = (Anchor<'a>, Symbol<'i>, &'a str);

/// The names of the member reads and calls without a certain receiver.
pub(super) fn open_members<'a, 'i>(
    documents: &Documents<'a, 'i>,
    external: &HashSet<Symbol<'i>>,
) -> HashSet<Anchor<'a>> {
    let mut origins = Origins::default();
    for (module, doc) in documents {
        let places = Places::of(module, doc);
        let mut writes = Writes {
            places: &places,
            origins: &mut origins,
            class: None,
        };
        writes.visit_body(&module.tree.body);
    }
    let mut members = Members {
        origins: &origins,
        external,
        open: HashSet::new(),
        shared: Vec::new(),
    };
    for (module, doc) in documents {
        let places = Places::of(module, doc);
        let mut reads = Reads {
            rel: &module.rel,
            places: &places,
            members: &mut members,
        };
        reads.visit_body(&module.tree.body);
    }
    let Members {
        mut open, shared, ..
    } = members;
    let names: HashSet<_> = shared.iter().map(|(_, _, name)| *name).collect();
    let declared = declared_members(documents, external, &names);
    let ambiguous = shared.iter().filter(|(_, target, name)| {
        let named = declared.get(*name);
        named.is_some_and(|members| members.iter().any(|member| member != target))
    });
    open.extend(ambiguous.map(|(read, _, _)| *read));
    open
}

/// The members of the project classes that have one of `names`.
fn declared_members<'i>(
    documents: &Documents<'_, 'i>,
    external: &HashSet<Symbol<'i>>,
    names: &HashSet<&str>,
) -> HashMap<String, HashSet<Symbol<'i>>> {
    let symbols: HashSet<_> = documents
        .iter()
        .flat_map(|(_, doc)| doc.occurrences())
        .map(|occurrence| occurrence.symbol)
        .filter(|symbol| symbol.owner().is_some() && !external.contains(symbol))
        .collect();
    let mut declared: HashMap<_, HashSet<_>> = HashMap::new();
    for symbol in symbols {
        let name = symbol
            .member_name()
            .filter(|name| names.contains(name.as_str()));
        if let Some(name) = name {
            declared.entry(name).or_default().insert(symbol);
        }
    }
    declared
}

/// The symbols of one document in source order.
struct Places<'i>(Vec<(usize, usize, Symbol<'i>)>);

impl<'i> Places<'i> {
    fn of(module: &Module, doc: &Document<'i>) -> Self {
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

    fn at(&self, range: TextRange) -> Option<Symbol<'i>> {
        let key = (range.start().to_usize(), range.end().to_usize());
        let found = self
            .0
            .binary_search_by_key(&key, |(start, end, _)| (*start, *end));
        found.ok().map(|index| self.0[index].2)
    }

    /// The symbol of a name or of the last part of a path.
    fn named(&self, expr: &Expr) -> Option<Symbol<'i>> {
        match expr {
            Expr::Name(name) => self.at(name.range()),
            Expr::Attribute(node) => self.at(node.attr.range()),
            _ => None,
        }
    }

    /// The symbols that give the value of `expr`, from the outside in. `None`: another form.
    fn value(&self, expr: &Expr) -> Option<Value<'i>> {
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
struct Value<'i>(Vec<(Symbol<'i>, bool)>);

/// What an annotation writes.
#[derive(Default)]
struct Type<'i> {
    classes: Vec<Symbol<'i>>,
    /// A union has more than one type besides `None`.
    several: bool,
    /// A union has a type that is no class for Pyrefly.
    unresolved: bool,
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
            let class = self.places.named(name).is_some_and(Symbol::is_class);
            let nested = part.is_bin_op_expr() || self.places.names_union(name);
            self.found.unresolved |= !class && !nested;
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
    ruff_python_ast::helpers::any_over_expr(expr, |part| part.is_bin_op_expr())
}

/// What the source writes for one variable, field or function.
#[derive(Default)]
struct Origin<'i> {
    writes: usize,
    declared: Option<Type<'i>>,
    value: Option<Value<'i>>,
}

type Origins<'i> = HashMap<Symbol<'i>, Origin<'i>>;

struct Writes<'p, 'i> {
    places: &'p Places<'i>,
    origins: &'p mut Origins<'i>,
    /// The class whose body the walk reads.
    class: Option<Symbol<'i>>,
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
        if let (Some(symbol), Some(value)) = (symbol, self.places.value(value)) {
            self.origins.entry(symbol).or_default().value = Some(value);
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
        let outer = self.class;
        match stmt {
            Stmt::ClassDef(node) => self.class = self.places.at(node.name.range()),
            Stmt::FunctionDef(node) => {
                self.class = None;
                self.signature(node, outer);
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
            }
            Stmt::For(node) => self.give(&node.target, &node.iter),
            _ => {}
        }
        visitor::walk_stmt(self, stmt);
        self.class = outer;
    }

    fn visit_comprehension(&mut self, node: &'a Comprehension) {
        self.give(&node.target, &node.iter);
        visitor::walk_comprehension(self, node);
    }

    fn visit_pattern(&mut self, pattern: &'a Pattern) {
        if let Some(name) = pattern_name(pattern) {
            self.write(name.range());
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
            Expr::Name(node) if !node.ctx.is_load() => self.write(node.range()),
            Expr::Attribute(node) if !node.ctx.is_load() => self.write(node.attr.range()),
            _ => {}
        }
        visitor::walk_expr(self, expr);
    }
}

enum Receiver {
    /// One written type.
    Certain,
    /// Another class can stand behind the value.
    Shared,
    /// A type of a union is not resolved.
    Open,
}

struct Members<'p, 'i, 'a> {
    origins: &'p Origins<'i>,
    external: &'p HashSet<Symbol<'i>>,
    open: HashSet<Anchor<'a>>,
    shared: Vec<SharedRead<'a, 'i>>,
}

impl<'i> Members<'_, 'i, '_> {
    fn receiver(&self, value: Option<&Value<'i>>, target: Symbol<'i>, depth: usize) -> Receiver {
        // A name of a module has no receiver type.
        let Some(owner) = target.owner() else {
            return Receiver::Certain;
        };
        let Some(Value(steps)) = value.filter(|_| depth < CHAIN) else {
            return Receiver::Shared;
        };
        let outside = self.external.contains(&target);
        for (symbol, several) in steps {
            if symbol.is_class() {
                return certain(outside || !self.external.contains(symbol));
            }
            if let Some(origin) = self.origins.get(symbol) {
                return self.origin(origin, (target, owner), depth);
            }
            // The type of an external call can come from an argument, as in `max(a, b)`.
            if *several && !outside {
                return Receiver::Shared;
            }
        }
        let last = steps.last().and_then(|(symbol, _)| symbol.qualified_name());
        certain(outside || last.as_deref() == Some(SUPER))
    }

    fn origin(
        &self,
        origin: &Origin<'i>,
        (target, owner): (Symbol<'i>, &str),
        depth: usize,
    ) -> Receiver {
        match &origin.declared {
            Some(written) if written.unresolved => Receiver::Open,
            Some(written) if origin.writes == 1 && !written.several => certain(
                self.external.contains(&target)
                    || written.classes.iter().any(|class| class.is(owner)),
            ),
            None if origin.writes == 1 => self.receiver(origin.value.as_ref(), target, depth + 1),
            _ => Receiver::Shared,
        }
    }
}

fn certain(one_type: bool) -> Receiver {
    if one_type {
        Receiver::Certain
    } else {
        Receiver::Shared
    }
}

struct Reads<'p, 'q, 'i, 'a> {
    rel: &'a str,
    places: &'p Places<'i>,
    members: &'p mut Members<'q, 'i, 'a>,
}

impl<'a> Visitor<'a> for Reads<'_, '_, '_, 'a> {
    fn visit_expr(&mut self, expr: &'a Expr) {
        visitor::walk_expr(self, expr);
        let Expr::Attribute(node) = expr else { return };
        let Some(target) = self.places.at(node.attr.range()) else {
            return;
        };
        let value = self.places.value(&node.value);
        let read = place(self.rel, node.attr.range());
        match self.members.receiver(value.as_ref(), target, 0) {
            Receiver::Certain => {}
            Receiver::Shared => self.members.shared.push((read, target, node.attr.as_str())),
            Receiver::Open => {
                self.members.open.insert(read);
            }
        }
    }
}
