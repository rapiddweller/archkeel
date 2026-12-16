// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! A mapping annotation can identify a value only on a closed path of uses.
//! Record admissible name uses at their parent, then check every load in the body.
//! Unclassified uses veto evidence for that name. They never supply a type.

use std::collections::{HashMap, HashSet};

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{CmpOp, Expr, ExprContext, InterpolatedStringElement};
use ruff_text_size::{Ranged, TextRange};

#[derive(Default)]
pub(super) struct Reads<'a> {
    projections: HashMap<TextRange, &'a Expr>,
    mapping_reads: HashSet<TextRange>,
    value_uses: HashSet<TextRange>,
    open_mappings: HashSet<&'a str>,
    open_values: HashSet<&'a str>,
    owners: HashMap<&'a str, Vec<&'a str>>,
    member_writes: HashSet<(&'a str, &'a str)>,
}

impl<'a> Reads<'a> {
    fn record(&mut self, expr: &Expr, receiver: &'a Expr, target: Option<&'a str>) {
        let Expr::Name(name) = receiver else { return };
        self.mapping_reads.insert(receiver.range());
        self.projections.insert(expr.range(), receiver);
        if let Some(target) = target {
            self.owners
                .entry(target)
                .or_default()
                .push(name.id.as_str());
        }
    }

    pub(super) fn assignment(&mut self, targets: &'a [Expr], value: &'a Expr) {
        if let [Expr::Name(name)] = targets {
            if matches!(
                value,
                Expr::ListComp(_) | Expr::SetComp(_) | Expr::Generator(_) | Expr::If(_)
            ) {
                self.result(value);
            } else {
                self.lookup(value, Some(name.id.as_str()));
            }
        }
    }

    fn lookup(&mut self, expr: &'a Expr, target: Option<&'a str>) {
        match expr {
            Expr::Subscript(item) if item.ctx == ExprContext::Load => {
                self.record(expr, &item.value, target)
            }
            Expr::Call(call)
                if call.arguments.keywords.is_empty()
                    && matches!(call.arguments.args.as_ref(), [key] if !matches!(key, Expr::Starred(_))) =>
            {
                if let Some(attr) = call
                    .func
                    .as_attribute_expr()
                    .filter(|a| a.attr.as_str() == "get")
                {
                    self.record(expr, &attr.value, target);
                }
            }
            _ => {}
        }
    }

    pub(super) fn view(&mut self, iter: &'a Expr, target: &'a str, method: &str) {
        let Some(call) = iter.as_call_expr().filter(|c| c.arguments.is_empty()) else {
            return;
        };
        if let Some(attr) = call
            .func
            .as_attribute_expr()
            .filter(|a| a.attr.as_str() == method)
        {
            self.record(iter, &attr.value, Some(target));
        }
    }

    // An intermediate attribute can itself be the receiver of a store or an
    // opaque call. Certify the terminal member of a result expression only.
    pub(super) fn result(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Attribute(attr)
                if attr.ctx == ExprContext::Load
                    && !crate::survey::value::exposes_receiver(attr.attr.as_str()) =>
            {
                self.value_uses.insert(attr.value.range());
                self.lookup(&attr.value, None);
            }
            Expr::ListComp(comp) => self.result(&comp.elt),
            Expr::SetComp(comp) => self.result(&comp.elt),
            Expr::Generator(comp) => self.result(&comp.elt),
            Expr::If(choice) => {
                self.result(&choice.body);
                self.result(&choice.orelse);
            }
            _ => {
                for item in crate::survey::value::sequence_elts(expr).unwrap_or_default() {
                    self.result(item);
                }
            }
        }
    }

    pub(super) fn observe(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Attribute(attr) if attr.ctx != ExprContext::Load => {
                // The scope records named writes, including those that replace the receiver.
                self.value_uses.insert(attr.value.range());
            }
            Expr::FString(text) => text.value.elements().for_each(|element| {
                if let InterpolatedStringElement::Interpolation(item) = element {
                    self.result(&item.expression);
                }
            }),
            Expr::Compare(c) => {
                for operand in &c.operands {
                    self.result(operand);
                }
                if let ([CmpOp::Is | CmpOp::IsNot], [value, Expr::NoneLiteral(_)]) =
                    (&*c.ops, &*c.operands)
                {
                    self.value_uses.insert(value.range());
                }
            }
            Expr::Name(name) if name.ctx == ExprContext::Load => {
                if !self.mapping_reads.remove(&expr.range()) {
                    self.open_mappings.insert(name.id.as_str());
                }
                if !self.value_uses.remove(&expr.range()) {
                    self.open_values.insert(name.id.as_str());
                }
            }
            _ => {}
        }
    }

    pub(super) fn finish(&mut self, writes: &HashSet<(&'a str, Option<&'a str>)>) {
        for value in &self.open_values {
            if let Some(owners) = self.owners.get(value) {
                self.open_mappings.extend(owners);
            }
        }
        for &(value, member) in writes {
            let Some(owners) = self.owners.get(value) else {
                continue;
            };
            if let Some(member) = member {
                self.member_writes
                    .extend(owners.iter().map(|&owner| (owner, member)));
            } else {
                self.open_mappings.extend(owners);
            }
        }
        self.projections.retain(|_, owner| matches!(owner, Expr::Name(n) if !self.open_mappings.contains(n.id.as_str())));
    }

    pub(super) fn replaced(&self, receiver: &Expr, member: &str) -> bool {
        if self.member_writes.is_empty() {
            return false;
        }
        let changed = |owner| self.member_writes.contains(&(owner, member));
        match receiver {
            Expr::Name(n) => self
                .owners
                .get(n.id.as_str())
                .is_some_and(|owners| owners.iter().any(|&owner| changed(owner))),
            _ => matches!(self.owner(receiver), Some(Expr::Name(n)) if changed(n.id.as_str())),
        }
    }

    pub(super) fn owner(&self, expr: &Expr) -> Option<&'a Expr> {
        self.projections.get(&expr.range()).copied()
    }
}

// The enclosing scope cannot classify uses captured by a nested definition.
// Visit those names without collecting member sites or granting projections.
impl<'a> Visitor<'a> for Reads<'a> {
    fn visit_expr(&mut self, expr: &'a Expr) {
        if matches!(expr, Expr::Name(_)) {
            self.observe(expr);
        } else {
            visitor::walk_expr(self, expr);
        }
    }
}

#[test]
fn a_comprehension_that_exposes_the_receiver_opens_the_mapping() {
    use super::member_scope::AttributeUses;
    for (member, closed) in [("run", true), ("__dict__", false), ("__class__", false)] {
        let source =
            format!("a = [v.{member} for v in m.values()]\na[0]['run'] = other\nreturn m[0].run");
        let tree = ruff_python_parser::parse_module(&source)
            .unwrap()
            .into_syntax();
        let uses = AttributeUses::of(&tree.body, None);
        let (last, _) = uses.attributes.last().unwrap();
        assert_eq!(
            uses.mappings.owner(&last.value).is_some(),
            closed,
            "{member}"
        );
    }
}
