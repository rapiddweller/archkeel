// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Possible receiver identities only veto a proof. A shared spelling never grants one.

use crate::survey::value::{assignment_parts, sequence_elts};
use archkeel_facts::{ImportFact, Record};
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, Stmt};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(super) struct Receivers {
    changed: HashSet<String>,
    sources: HashMap<String, HashSet<String>>,
}

fn terminal(expr: &Expr) -> Option<&str> {
    match expr {
        Expr::Name(name) => Some(name.id.as_str()),
        Expr::Attribute(a) => Some(a.attr.as_str()),
        _ => None,
    }
}

// A callee can store through a parameter. Follow the same possible sources as a direct store.
impl<'a> Visitor<'a> for Receivers {
    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Name(_) | Expr::Attribute(_) => self.store(expr),
            // The outer call receives the result. Walk handles the inner call separately.
            Expr::Call(_) => {}
            _ => visitor::walk_expr(self, expr),
        }
    }
}

impl Receivers {
    pub(super) fn aliases(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::ImportFrom(node) => self.imports(&node.names),
            Stmt::Import(node) => self.imports(&node.names),
            _ => {
                let Some((targets, Some(value))) = assignment_parts(stmt) else {
                    return;
                };
                for target in targets {
                    self.assignment(target, value);
                }
            }
        }
    }

    fn imports(&mut self, names: &[ruff_python_ast::Alias]) {
        for alias in names {
            if let Some(name) = &alias.asname {
                self.link(name.as_str(), alias.name.as_str());
            }
        }
    }

    pub(super) fn assignment(&mut self, target: &Expr, value: &Expr) {
        if let Some(targets) = sequence_elts(target) {
            self.unpack(targets, value);
        } else if let Expr::Starred(star) = target {
            self.assignment(&star.value, value);
        } else if let Expr::Named(named) = value {
            self.assignment(target, &named.value);
        } else if let Some(values) = sequence_elts(value) {
            for item in values {
                self.assignment(target, item);
            }
        } else if let Expr::Starred(star) = value {
            self.assignment(target, &star.value);
        } else if let (Some(name), Some(source)) = (terminal(target), terminal(value)) {
            self.link(name, source);
        }
    }

    fn unpack(&mut self, targets: &[Expr], value: &Expr) {
        if let Some(values) = sequence_elts(value).filter(|values| {
            values.len() == targets.len()
                && !targets
                    .iter()
                    .chain(*values)
                    .any(|e| matches!(e, Expr::Starred(_)))
        }) {
            for (item, source) in targets.iter().zip(values) {
                self.assignment(item, source);
            }
            return;
        }
        // Unknown positions can only veto a proof, never establish one.
        for item in targets {
            self.assignment(item, value);
        }
    }

    fn link(&mut self, name: &str, source: &str) {
        self.sources
            .entry(name.to_owned())
            .or_default()
            .insert(source.to_owned());
    }

    pub(super) fn store(&mut self, expr: &Expr) {
        if let Some(name) = terminal(expr) {
            self.changed.insert(name.to_owned());
        }
    }

    pub(super) fn propagate(&mut self) {
        let mut pending: Vec<_> = self.changed.iter().cloned().collect();
        while let Some(name) = pending.pop() {
            pending.extend(
                self.sources
                    .remove(&name)
                    .into_iter()
                    .flatten()
                    .filter(|source| self.changed.insert(source.clone())),
            );
        }
        self.sources.clear();
    }

    pub(super) fn contains(&self, name: &str) -> bool {
        self.changed.contains(name)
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
