// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Possible receiver identities only veto a proof. A shared spelling never grants one.

use super::{Expr, HashMap, HashSet, ImportFact, Record, Stmt, WRITERS};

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

impl Receivers {
    pub(super) fn aliases(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::ImportFrom(node) => {
                for (name, source) in node
                    .names
                    .iter()
                    .filter_map(|a| Some((a.asname.as_ref()?, &a.name)))
                {
                    self.link(name.as_str(), source.as_str());
                }
            }
            Stmt::Assign(node) => {
                for target in &node.targets {
                    self.assignment(target, &node.value);
                }
            }
            Stmt::AnnAssign(node) => {
                if let Some(value) = &node.value {
                    self.assignment(&node.target, value);
                }
            }
            _ => {}
        }
    }

    fn assignment(&mut self, target: &Expr, value: &Expr) {
        if let (Some(name), Some(source)) = (terminal(target), terminal(value)) {
            self.link(name, source);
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
    let mut pending: Vec<_> = WRITERS.iter().map(|name| ("builtins", *name)).collect();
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
