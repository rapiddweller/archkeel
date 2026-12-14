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
    sources: HashMap<String, Inputs>,
}

#[derive(Default)]
pub(super) struct Inputs {
    names: HashSet<String>,
}

// A store or an escape can expose any input of the receiver expression.
// Follow its syntax to the roots. No lookup of a Python implementation member is needed.
impl<'a> Visitor<'a> for Inputs {
    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Name(n) => {
                self.names.insert(n.id.to_string());
            }
            Expr::Attribute(a) => {
                self.names.insert(a.attr.to_string());
                self.visit_expr(&a.value);
            }
            _ => visitor::walk_expr(self, expr),
        }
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

    pub(super) fn aliases(&mut self, stmt: &Stmt, function: Option<&str>) {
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
            Stmt::Return(node) => self.flow(function, node.value.as_deref()),
            _ => {}
        }
    }

    pub(super) fn flow(&mut self, target: Option<&str>, value: Option<&Expr>) {
        if let (Some(name), Some(value)) = (target, value) {
            self.sources
                .entry(name.to_owned())
                .or_default()
                .visit_expr(value);
        }
    }

    pub(super) fn assignment(&mut self, target: &Expr, value: &Expr) {
        if value.is_literal_expr() {
            return;
        }
        // Every input of an assigned expression is a possible origin. A compound
        // target can export any of them, so do not simulate container contents.
        match target {
            Expr::Name(dst) => self.flow(Some(dst.id.as_str()), Some(value)),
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
        let mut pending: Vec<_> = self.escaped.names.iter().cloned().collect();
        while let Some(name) = pending.pop() {
            pending.extend(
                self.sources
                    .remove(&name)
                    .into_iter()
                    .flat_map(|inputs| inputs.names)
                    .filter(|source| self.escaped.names.insert(source.clone())),
            );
        }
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
