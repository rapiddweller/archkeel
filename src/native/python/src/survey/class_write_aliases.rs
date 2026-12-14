// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Possible receiver identities only veto a proof. A shared spelling never grants one.

use crate::survey::value::assignment_parts;
use archkeel_facts::{ImportFact, Record};
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, Stmt};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(super) struct Receivers {
    pub(super) escaped: Inputs,
    pub(super) returned: Inputs,
    sources: HashMap<String, Inputs>,
}

#[derive(Default)]
pub(super) struct Inputs {
    names: HashSet<String>,
    callees: HashSet<String>,
    receivers: HashSet<String>,
}

// A returned call gives the caller its result, not its callee. A projection
// from that result can expose its receiver again, as in Page().__class__.
impl<'a> Visitor<'a> for Inputs {
    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Call(call) => {
                Roots(&mut self.callees).visit_expr(&call.func);
                self.visit_arguments(&call.arguments);
            }
            Expr::Attribute(attr) => {
                self.names.insert(attr.attr.to_string());
                Roots(&mut self.receivers).visit_expr(&attr.value);
            }
            Expr::Name(name) => {
                self.names.insert(name.id.to_string());
            }
            _ => visitor::walk_expr(self, expr),
        }
    }
}

struct Roots<'a>(&'a mut HashSet<String>);

impl<'a> Visitor<'a> for Roots<'_> {
    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Name(name) => {
                self.0.insert(name.id.to_string());
            }
            Expr::Attribute(attr) => {
                self.0.insert(attr.attr.to_string());
            }
            _ => {}
        }
        visitor::walk_expr(self, expr);
    }
}

impl Receivers {
    // All imports, including sources outside the selected package, contribute possible
    // origins. Only the import resolver can establish a binding.
    pub(super) fn import(&mut self, record: &Record<ImportFact>) {
        let data = record.payload().data();
        let Some(binding) = data.binding.as_deref() else {
            return;
        };
        if let Some(symbol) = data.symbol.as_deref() {
            self.link(binding, symbol);
        }
        self.link(binding, data.target_module.as_str());
    }

    pub(super) fn aliases(&mut self, stmt: &Stmt) {
        if let Some((targets, Some(value))) = assignment_parts(stmt) {
            for target in targets {
                self.assignment(target, value);
            }
            return;
        }
        match stmt {
            // In-place operations can export the operand through an existing alias.
            Stmt::AugAssign(node) => self.escaped.visit_expr(&node.value),
            Stmt::For(node) => self.assignment(&node.target, &node.iter),
            Stmt::With(node) => node.items.iter().for_each(|item| {
                if let Some(target) = &item.optional_vars {
                    self.assignment(target, &item.context_expr);
                }
            }),
            // A capture can expose an arbitrary part of the subject.
            Stmt::Match(node) => self.escaped.visit_expr(&node.subject),
            // The caller can obtain a result by implicit dispatch. No written
            // function name is required at that site.
            Stmt::Return(node) => {
                if let Some(value) = &node.value {
                    self.returned.visit_expr(value);
                }
            }
            _ => {}
        }
    }

    pub(super) fn assignment(&mut self, target: &Expr, value: &Expr) {
        if value.is_literal_expr() {
            return;
        }
        // Every input of an assigned expression is a possible origin. A compound
        // target can export any of them, so do not simulate container contents.
        match target {
            Expr::Name(dst) => self
                .sources
                .entry(dst.id.to_string())
                .or_default()
                .visit_expr(value),
            _ => self.escaped.visit_expr(value),
        }
    }

    fn link(&mut self, name: &str, source: &str) {
        self.sources
            .entry(name.to_owned())
            .or_default()
            .names
            .insert(source.to_owned());
    }

    pub(super) fn propagate(&mut self) {
        // A returned value follows aliases. A projection or write follows
        // every input, including a constructor. Visit each edge at most twice.
        let mut pending: Vec<_> = self.returned.names.drain().collect();
        while let Some(name) = pending.pop() {
            if !self.returned.names.insert(name.clone()) {
                continue;
            }
            if let Some(inputs) = self.sources.get(&name) {
                self.escaped.names.extend(inputs.receivers.iter().cloned());
                pending.extend(inputs.names.iter().cloned());
            }
        }
        self.escaped.names.extend(self.returned.receivers.drain());
        self.escaped.names.extend(self.escaped.receivers.drain());
        self.escaped.names.extend(self.escaped.callees.drain());
        pending.extend(self.escaped.names.iter().cloned());
        while let Some(name) = pending.pop() {
            let inputs = self.sources.remove(&name);
            self.escaped.names.insert(name);
            let Some(inputs) = inputs else {
                continue;
            };
            pending.extend(inputs.names);
            pending.extend(inputs.receivers);
            pending.extend(inputs.callees);
        }
        self.escaped.names.extend(self.returned.names.drain());
        self.sources.clear();
    }

    pub(super) fn contains(&self, name: &str) -> bool {
        self.escaped.names.contains(name)
    }
}

/// A possible write matters even through ambiguous or function-local imports.
/// Follow each import edge at most once, including cycles and renamed re-exports.
pub(super) fn writer_aliases<'a>(
    records: impl Iterator<Item = &'a Record<ImportFact>>,
    writers: &[&str],
) -> HashMap<String, HashSet<String>> {
    let mut consumers = HashMap::new();
    for record in records {
        let data = record.payload().data();
        if let (Some(symbol), Some(binding)) = (data.symbol.as_deref(), data.binding.as_deref()) {
            consumers
                .entry((data.target_module.as_str(), symbol))
                .or_insert_with(Vec::new)
                .push((data.source_module.as_str(), binding));
        }
    }
    let mut aliases: HashMap<String, HashSet<String>> = HashMap::new();
    let mut pending: Vec<_> = writers.iter().map(|name| ("builtins", *name)).collect();
    while let Some(writer) = pending.pop() {
        if let Some(imports) = consumers.remove(&writer) {
            for (module, binding) in imports {
                aliases
                    .entry(module.to_owned())
                    .or_default()
                    .insert(binding.to_owned());
                pending.push((module, binding));
            }
        }
    }
    aliases
}
