// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! `ty` 1.5.0 does not return for a type alias that two strings name, over another alias
//! (`O = Dict[str, "J"]`, `A = List["J"]`, `J = Union[O, A]`). Delete this file when `ty` does
//! (AD-4408, #3131).

use std::collections::{BTreeMap, HashMap, HashSet};

use ruff_python_ast::helpers::any_over_expr;
use ruff_python_ast::visitor::{walk_expr, walk_stmt, Visitor};
use ruff_python_ast::{Expr, Parameter, Stmt};
use ruff_python_parser::parse_expression;
use ruff_text_size::TextRange;

use crate::module::{plain_name, Module};

#[derive(Default)]
struct Aliases<'a> {
    /// The names that the value of each alias reads. A name in a string has the place of the string.
    uses: HashMap<&'a str, Vec<(String, Option<TextRange>)>>,
    bindings: HashMap<&'a str, usize>,
}

impl<'a> Visitor<'a> for Aliases<'a> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        let assigned = match stmt {
            Stmt::Assign(node) => node.targets.first().zip(Some(&*node.value)),
            Stmt::AnnAssign(node) => Some(&*node.target).zip(node.value.as_deref()),
            _ => None,
        };
        let alias = assigned.and_then(|(target, value)| Some((plain_name(target)?, value)));
        if let Some((alias, value @ (Expr::Name(_) | Expr::Subscript(_) | Expr::BinOp(_)))) = alias
        {
            let uses = self.uses.entry(alias).or_default();
            any_over_expr(value, |expr| {
                uses.extend(plain_name(expr).map(|name| (name.to_owned(), None)));
                uses.extend(names_in_string(expr));
                false
            });
        }
        walk_stmt(self, stmt);
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        if let Expr::Name(name) = expr {
            *self.bindings.entry(&name.id).or_default() += usize::from(!name.ctx.is_load());
        }
        walk_expr(self, expr);
    }

    fn visit_parameter(&mut self, parameter: &'a Parameter) {
        *self.bindings.entry(&parameter.name).or_default() += 1;
    }
}

fn names_in_string(expr: &Expr) -> Vec<(String, Option<TextRange>)> {
    let mut names = Vec::new();
    let string = expr.as_string_literal_expr();
    let part = string.and_then(|string| string.as_single_part_string());
    let inner = part.and_then(|part| parse_expression(part.value.trim()).ok());
    if let Some((part, inner)) = part.zip(inner) {
        let place = Some(part.content_range());
        any_over_expr(inner.expr(), |expr| {
            names.extend(plain_name(expr).map(|name| (name.to_owned(), place)));
            false
        });
    }
    names
}

impl<'a> Aliases<'a> {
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
    let mut closing: BTreeMap<&str, BTreeMap<_, _>> = BTreeMap::new();
    for (&alias, uses) in &found.uses {
        for (name, place) in uses {
            if let Some(place) = place.filter(|_| found.reaches(name, alias)) {
                let places = closing.entry(name).or_default();
                places.insert(place.start(), (place, alias));
            }
        }
    }
    // A dictionary read such as `key = node["parent"]` has the same form, but binds a name again.
    let once = |name: &str| found.bindings.get(name) == Some(&1);
    closing.retain(|name, places| {
        let mut aliases = places.values().map(|(_, alias)| *alias);
        places.len() > 1 && once(name) && aliases.clone().all(once) && aliases.any(|a| a != *name)
    });
    let blank: BTreeMap<_, _> = closing.into_values().flatten().collect();
    for (place, alias) in blank.into_values() {
        let (rel, line) = (&module.rel, module.location(&place).line);
        limits.push(format!(
            "{rel}:{line}: the type alias `{alias}` names itself, so its type is not known"
        ));
        text.replace_range(place.to_std_range(), &" ".repeat(place.len().to_usize()));
    }
    text
}
