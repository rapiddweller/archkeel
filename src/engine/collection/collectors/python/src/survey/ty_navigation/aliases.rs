// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! `ty` 1.5.0 does not return for `O = Dict[str, "J"]`, `A = List["J"]`, `J = Union[O, A]`.
//! Delete this file when `ty` does (AD-4408, #3131).

use std::collections::{BTreeMap, HashSet};

use ruff_python_ast::{visitor, visitor::Visitor, Alias, Expr, Operator, Stmt};
use ruff_python_parser::parse_expression;
use ruff_text_size::TextRange;

use crate::module::{plain_name, Module};

/// The names that each alias reads, in all scopes. A name in a string has the place of the string.
#[derive(Default)]
struct Aliases {
    uses: BTreeMap<String, Vec<(String, Option<TextRange>)>>,
    read: Vec<(String, Option<TextRange>)>,
    string: Option<TextRange>,
}

impl Visitor<'_> for Aliases {
    fn visit_stmt(&mut self, stmt: &Stmt) {
        let (targets, value) = match stmt {
            Stmt::Assign(node) => (&node.targets[..], Some(&*node.value)),
            Stmt::AnnAssign(node) => (std::slice::from_ref(&*node.target), node.value.as_deref()),
            _ => return visitor::walk_stmt(self, stmt),
        };
        if let Some(value @ (Expr::Name(_) | Expr::Subscript(_) | Expr::BinOp(_))) = value {
            self.read.clear();
            self.visit_expr(value);
            for alias in targets.iter().filter_map(plain_name) {
                let uses = self.uses.entry(alias.to_owned()).or_default();
                uses.extend_from_slice(&self.read);
            }
        }
    }

    fn visit_alias(&mut self, import: &Alias) {
        let bound = import.asname.as_ref().unwrap_or(&import.name);
        let uses = self.uses.entry(bound.to_string()).or_default();
        uses.push((import.name.to_string(), None));
    }

    fn visit_expr(&mut self, expr: &Expr) {
        self.read
            .extend(plain_name(expr).map(|name| (name.to_owned(), self.string)));
        match expr {
            // A string below a call or `Literal` is a value. An overloaded call needs it.
            Expr::Call(_) => {}
            Expr::Subscript(node) if self.is_literal(&node.value) => {}
            Expr::BinOp(node) if node.op != Operator::BitOr => {}
            Expr::StringLiteral(text) if self.string.is_none() => {
                self.string = text
                    .as_single_part_string()
                    .map(|part| part.content_range());
                if let Ok(inner) = parse_expression(text.value.to_str().trim()) {
                    self.visit_expr(inner.expr());
                }
                self.string = None;
            }
            _ => visitor::walk_expr(self, expr),
        }
    }
}

impl Aliases {
    fn is_literal(&self, base: &Expr) -> bool {
        match base {
            Expr::Attribute(node) => &node.attr == "Literal",
            _ => plain_name(base).is_some_and(|name| self.reaches(name, "Literal")),
        }
    }

    fn reaches(&self, from: &str, alias: &str) -> bool {
        let (mut seen, mut pending) = (HashSet::new(), vec![from]);
        while let Some(name) = pending.pop() {
            if seen.insert(name) {
                let uses = self.uses.get(name).into_iter().flatten();
                pending.extend(uses.map(|(name, _)| name.as_str()));
            }
        }
        seen.contains(alias)
    }
}

/// The text for `ty`. Each string that closes such a cycle is blank, and `limits` names its place.
pub(super) fn without_cycles(module: &Module, limits: &mut Vec<String>) -> String {
    let mut text = module.text().to_owned();
    let mut found = Aliases::default();
    found.visit_body(&module.tree.body);
    let mut closing = Vec::new();
    for (alias, uses) in &found.uses {
        let closes = uses.iter().filter(|(name, _)| found.reaches(name, alias));
        closing.extend(closes.filter_map(|(_, place)| Some(((*place)?, alias))));
    }
    closing.sort_by_key(|(place, _)| place.start());
    for &(place, alias) in &closing {
        let same = |other: &str| found.reaches(alias, other) && found.reaches(other, alias);
        // `ty` returns if one alias holds all strings of the cycle.
        if closing.iter().any(|(_, by)| *by != alias && same(by)) {
            let (rel, line) = (&module.rel, module.location(&place).line);
            limits.push(format!(
                "{rel}:{line}: the type alias `{alias}` names itself, so its type is not known"
            ));
            text.replace_range(place.to_std_range(), &" ".repeat(place.len().to_usize()));
        }
    }
    limits.dedup();
    text
}
