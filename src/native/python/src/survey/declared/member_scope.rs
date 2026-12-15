// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! AST extraction of non-call attribute reads, comprehension iterables, and sole local bindings
//! inside a module or function body.

use std::collections::{HashMap, HashSet};

use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId};
use archkeel_facts::nested::ResultBinding;
use archkeel_facts::vocab::{Area, MethodKind};
use archkeel_facts::Record;
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, ExprAttribute, ExprContext, Stmt, StmtFunctionDef};
use ruff_text_size::{Ranged, TextRange, TextSize};

use super::super::members::method_kind;
use super::super::reader::Reader;
use super::super::scope::{never, Stored};
use crate::survey::binders::Binders;
use crate::survey::bound::Bound;
use crate::survey::value::sequence_elts;

/// The binding that `name = A()` stores.
pub(super) fn result_binding(
    reader: &mut Reader<'_, '_>,
    source_id: &str,
    item: &Stored<'_>,
) -> ResultBinding {
    let crate::module::Location { line, column, .. } = reader.module.location(item.statement);
    let id = stable_id(
        "BIND",
        &[
            Part::Text(source_id),
            Part::Text(item.name),
            Part::Number(line),
            Part::Number(column),
        ],
    );
    ResultBinding {
        annotation: item.annotation.clone(),
        inferred_type: None,
        definition_contexts: Vec::new(),
        evidence_ids: vec![EvidenceId::new(reader.evidence(item.statement))],
        id: FactId::new(id),
        initializer: item.initializer.clone(),
        name: item.name.to_owned(),
        target_kind: "name".to_owned(),
    }
}

pub(super) fn record<D>(
    reader: &mut Reader<'_, '_>,
    (source_id, qualname): (&str, &str),
    node: &impl Ranged,
    (title, data): (String, D),
) -> Record<D> {
    let module = reader.module;
    // The span, not the start: `f()()` and `f()` start at the same place.
    let (start, end) = (node.start().to_usize(), node.end().to_usize());
    let id = stable_id(
        "SITE",
        &[
            Part::Text(source_id),
            Part::Number(i64::try_from(start).unwrap_or(i64::MAX)),
            Part::Number(i64::try_from(end).unwrap_or(i64::MAX)),
            Part::Text(&title),
        ],
    );
    let mut subjects = vec![qualname.to_owned(), module.name.clone()];
    subjects.sort();
    subjects.dedup();
    Record::fact(
        FactId::new(id),
        Area::Source,
        title,
        subjects,
        vec![EvidenceId::new(reader.evidence(node))],
        data,
    )
}

#[derive(Clone, Copy)]
pub(super) enum ScopedBinding<'a> {
    Element(&'a Expr),
    PairValue(&'a Expr),
    Lookup(&'a Expr),
    Hidden,
}

/// Non-call `ExprAttribute` reads and comprehension variable sources inside one body.
#[derive(Default)]
pub(super) struct AttributeUses<'a> {
    pub(super) mappings: super::mapping_reads::Reads<'a>,
    pub attributes: Vec<(&'a ExprAttribute, bool)>,
    pub scoped: HashMap<TextSize, ScopedBinding<'a>>,
    callees: HashSet<TextRange>,
    writes: HashSet<(&'a str, Option<&'a str>)>,
    writer_aliases: Option<&'a HashSet<String>>,
    aliases: Vec<(&'a str, &'a str)>,
    comp_stack: Vec<(&'a str, ScopedBinding<'a>)>,
    dead: bool,
}

impl<'a> AttributeUses<'a> {
    /// Collect all non-call `ExprAttribute` loads and comprehension bindings of `body`.
    pub(super) fn of(body: &'a [Stmt], writer_aliases: Option<&'a HashSet<String>>) -> Self {
        let mut found = Self {
            writer_aliases,
            ..Self::default()
        };
        found.visit_body(body);
        found.mappings.finish(&found.writes);
        if found.writes.is_empty() || found.aliases.is_empty() {
            return found;
        }
        let mut changed: HashSet<_> = found.writes.iter().map(|(name, _)| *name).collect();
        for &(alias, original) in found.aliases.iter().rev() {
            if changed.contains(alias) && changed.insert(original) {
                found.writes.insert((original, None));
            }
        }
        found
    }

    // A computed name may replace any member on this receiver.
    pub(super) fn replaced(&self, name: &str, member: &str) -> bool {
        self.writes.contains(&(name, None)) || self.writes.contains(&(name, Some(member)))
    }

    fn alias(&mut self, targets: &'a [Expr], value: &'a Expr) {
        self.mappings.assignment(targets, value);
        let Expr::Name(original) = value else { return };
        for target in targets {
            if let Expr::Name(alias) = target {
                self.aliases.push((alias.id.as_str(), original.id.as_str()));
            }
        }
    }

    fn record_writer_call(&mut self, call: &'a ruff_python_ast::ExprCall) {
        if let Expr::Attribute(attr) = &*call.func {
            self.record_write(&attr.value, None);
        }
        if let [receiver, key, ..] = call.arguments.args.as_ref() {
            let member = key.as_string_literal_expr().map(|text| text.value.to_str());
            self.record_write(receiver, member);
        }
    }

    fn record_write(&mut self, receiver: &'a Expr, member: Option<&'a str>) {
        if let Expr::Name(name) = receiver {
            let exact = member.filter(|m| !crate::survey::value::exposes_receiver(m));
            self.writes.insert((name.id.as_str(), exact));
        }
    }

    fn within(&mut self, dead: bool, body: &'a [Stmt]) {
        let before = self.dead;
        self.dead |= dead;
        self.visit_body(body);
        self.dead = before;
    }

    fn visit_comp(
        &mut self,
        generators: &'a [ruff_python_ast::Comprehension],
        visit_elts: impl FnOnce(&mut Self),
    ) {
        let saved_len = self.comp_stack.len();
        for gen in generators {
            self.push_comp_target(&gen.target, &gen.iter, None);
            for cond in &gen.ifs {
                self.visit_expr(cond);
            }
        }
        visit_elts(self);
        self.comp_stack.truncate(saved_len);
    }

    fn push_comp_target(&mut self, target: &'a Expr, iter: &'a Expr, body: Option<&Bound>) {
        let pair = sequence_elts(target).unwrap_or_default();
        let (name, binding) = match (target, pair) {
            (Expr::Name(n), _) => {
                self.mappings.view(iter, n.id.as_str(), "values");
                self.visit_expr(iter);
                (n, ScopedBinding::Element(iter))
            }
            (_, [Expr::Name(key), Expr::Name(value)]) if key.id != value.id => {
                self.mappings.view(iter, value.id.as_str(), "items");
                self.visit_expr(iter);
                self.comp_stack
                    .push((key.id.as_str(), ScopedBinding::Hidden));
                (value, ScopedBinding::PairValue(iter))
            }
            _ => {
                self.visit_expr(iter);
                self.visit_expr(target);
                return self.mask_comp_target(target);
            }
        };
        let id = name.id.as_str();
        let binding = if body.is_some_and(|b| !b.unbound(id)) {
            ScopedBinding::Hidden
        } else {
            binding
        };
        self.comp_stack.push((id, binding));
    }

    fn mask_comp_target(&mut self, target: &'a Expr) {
        match target {
            Expr::Name(name) => self
                .comp_stack
                .push((name.id.as_str(), ScopedBinding::Hidden)),
            Expr::Starred(star) => self.mask_comp_target(&star.value),
            _ => sequence_elts(target)
                .unwrap_or_default()
                .iter()
                .for_each(|item| self.mask_comp_target(item)),
        }
    }

    fn visit_block(&mut self, body: &'a [Stmt], loop_body: Option<&Bound>) {
        let before = self.dead;
        for stmt in body {
            self.visit_stmt(stmt);
            if matches!(
                stmt,
                Stmt::Return(_) | Stmt::Raise(_) | Stmt::Continue(_) | Stmt::Break(_)
            ) {
                self.dead = true;
            }
            let (Some(bound), Stmt::Assign(assign)) = (loop_body, stmt) else {
                continue;
            };
            let [Expr::Name(name)] = assign.targets.as_slice() else {
                continue;
            };
            if bound.sole(name.id.as_str(), stmt.start())
                && matches!(*assign.value, Expr::Subscript(_))
            {
                self.comp_stack
                    .push((name.id.as_str(), ScopedBinding::Lookup(&assign.value)));
            }
        }
        self.dead = before;
    }
}

impl<'a> Visitor<'a> for AttributeUses<'a> {
    fn visit_body(&mut self, body: &'a [Stmt]) {
        self.visit_block(body, None);
    }

    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        match stmt {
            Stmt::Return(node) => node.value.iter().for_each(|v| self.mappings.result(v)),
            Stmt::Assign(node) => self.alias(&node.targets, &node.value),
            Stmt::AnnAssign(node) => {
                if let Some(value) = &node.value {
                    self.alias(std::slice::from_ref(&*node.target), value);
                }
            }
            _ => {}
        }
        match stmt {
            Stmt::FunctionDef(_) | Stmt::ClassDef(_) => self.mappings.visit_stmt(stmt),
            Stmt::If(node) => {
                self.mappings.result(&node.test);
                self.visit_expr(&node.test);
                self.within(never(&node.test), &node.body);
                for clause in &node.elif_else_clauses {
                    let dead = clause.test.as_ref().is_some_and(never);
                    clause.test.iter().for_each(|test| self.visit_expr(test));
                    self.within(dead, &clause.body);
                }
            }
            Stmt::While(node) => {
                self.visit_expr(&node.test);
                self.within(never(&node.test), &node.body);
                self.visit_body(&node.orelse);
            }
            Stmt::For(node) => {
                let saved_len = self.comp_stack.len();
                let bound = Bound::of(&node.body);
                self.push_comp_target(&node.target, &node.iter, Some(&bound));
                self.visit_block(&node.body, Some(&bound));
                self.comp_stack.truncate(saved_len);
                self.visit_body(&node.orelse);
            }
            _ => visitor::walk_stmt(self, stmt),
        }
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        self.mappings.observe(expr);
        match expr {
            Expr::Lambda(_) => return self.mappings.visit_expr(expr),
            Expr::ListComp(comp) => {
                self.visit_comp(&comp.generators, |this| this.visit_expr(&comp.elt));
                return;
            }
            Expr::SetComp(comp) => {
                self.visit_comp(&comp.generators, |this| this.visit_expr(&comp.elt));
                return;
            }
            Expr::Generator(comp) => {
                self.visit_comp(&comp.generators, |this| this.visit_expr(&comp.elt));
                return;
            }
            Expr::DictComp(comp) => {
                let (key, value) = (&comp.key, &comp.value);
                self.visit_comp(&comp.generators, |this| {
                    key.iter().for_each(|k| this.visit_expr(k));
                    this.visit_expr(value);
                });
                return;
            }
            Expr::Call(call) => {
                let aliased = matches!(&*call.func, Expr::Name(n)
                    if self.writer_aliases.is_some_and(|aliases| aliases.contains(n.id.as_str())));
                if aliased || crate::survey::attribute_writer::writer(&call.func) {
                    self.record_writer_call(call);
                }
                if matches!(&*call.func, Expr::Attribute(_)) {
                    self.callees.insert(call.func.range());
                }
            }
            Expr::Attribute(attr) => {
                if attr.ctx != ExprContext::Load {
                    self.record_write(&attr.value, Some(attr.attr.as_str()));
                } else if !self.callees.remove(&attr.range()) {
                    self.attributes.push((attr, self.dead));
                }
            }
            Expr::Name(name) if name.ctx == ExprContext::Load => {
                if let Some((_, iter)) = self
                    .comp_stack
                    .iter()
                    .rev()
                    .find(|(bound, _)| *bound == name.id.as_str())
                {
                    self.scoped.insert(name.range().start(), *iter);
                }
            }
            _ => {}
        }
        visitor::walk_expr(self, expr);
    }
}

/// Only the immediate lookup in a two-statement body is independent of
/// intervening effects, including callbacks, closures and escaped aliases.
/// The caller separately proves the sole binding and default construction.
fn immediate_receiver(body: &[Stmt]) -> Option<TextSize> {
    let [Stmt::Assign(_), Stmt::Return(result)] = body else {
        return None;
    };
    let call = result.value.as_deref()?.as_call_expr()?;
    let attr = call.func.as_attribute_expr()?;
    if !call.arguments.is_empty() {
        return None;
    }
    Some(attr.value.as_name_expr()?.start())
}

/// Parameter annotations and sole local bindings of one body.
pub(super) struct LocalBindings<'a> {
    pub(super) immediate_receiver: Option<TextSize>,
    pub param_annotations: HashMap<&'a str, &'a Expr>,
    pub first_param: Option<&'a str>,
    pub local_annotations: HashMap<&'a str, &'a Expr>,
    pub local_values: HashMap<&'a str, &'a Expr>,
    pub loop_iters: HashMap<&'a str, &'a Expr>,
}

impl<'a> LocalBindings<'a> {
    pub(super) fn bind_parameters(
        &mut self,
        node: &'a StmtFunctionDef,
        bound_names: &HashSet<String>,
        is_method: bool,
        binders: &Binders,
    ) {
        // *args and **kwargs annotate the elements, not the tuple or mapping receiver.
        let fixed_params = node
            .parameters
            .posonlyargs
            .iter()
            .chain(&node.parameters.args)
            .chain(&node.parameters.kwonlyargs)
            .map(|item| &item.parameter);
        for param in fixed_params {
            if let Some(ann) = &param.annotation {
                self.param_annotations.insert(param.name.as_str(), &**ann);
            }
        }
        // An assignment can replace a parameter before the access, even inside a branch.
        self.param_annotations
            .retain(|name, _| !bound_names.contains(*name));
        let bind_receiver = is_method && !is_static_method(node, binders);
        self.first_param = if bind_receiver {
            node.parameters
                .posonlyargs
                .first()
                .or_else(|| node.parameters.args.first())
                .map(|item| item.parameter.name.as_str())
                .filter(|name| !bound_names.contains(*name))
        } else {
            None
        };
    }

    pub(super) fn of(body: &'a [Stmt], bound: &Bound, params: &HashSet<String>) -> Self {
        let mut local_annotations = HashMap::new();
        let mut local_values = HashMap::new();
        let mut loop_iters = HashMap::new();
        for stmt in body {
            record_sole_stmt_binding(
                stmt,
                bound,
                params,
                &mut local_annotations,
                &mut local_values,
                &mut loop_iters,
            );
        }
        Self {
            immediate_receiver: immediate_receiver(body),
            param_annotations: HashMap::new(),
            first_param: None,
            local_annotations,
            local_values,
            loop_iters,
        }
    }
}

fn record_sole_stmt_binding<'a>(
    stmt: &'a Stmt,
    bound: &Bound,
    params: &HashSet<String>,
    local_annotations: &mut HashMap<&'a str, &'a Expr>,
    local_values: &mut HashMap<&'a str, &'a Expr>,
    loop_iters: &mut HashMap<&'a str, &'a Expr>,
) {
    let start = stmt.range().start();
    match stmt {
        Stmt::AnnAssign(item) => {
            let Expr::Name(name) = &*item.target else {
                return;
            };
            let id = name.id.as_str();
            if bound.sole(id, start) && !params.contains(id) {
                local_annotations.insert(id, &*item.annotation);
                if let Some(value) = &item.value {
                    local_values.insert(id, &**value);
                }
            }
        }
        Stmt::Assign(item) if item.targets.len() == 1 => {
            let Expr::Name(name) = &item.targets[0] else {
                return;
            };
            let id = name.id.as_str();
            if bound.sole(id, start) && !params.contains(id) {
                local_values.insert(id, &*item.value);
            }
        }
        Stmt::For(item) => {
            let Expr::Name(name) = &*item.target else {
                return;
            };
            let id = name.id.as_str();
            if bound.sole(id, item.target.range().start()) && !params.contains(id) {
                loop_iters.insert(id, &*item.iter);
            }
        }
        _ => {}
    }
}

fn is_static_method(node: &StmtFunctionDef, binders: &Binders) -> bool {
    if matches!(method_kind(node, binders), Some(MethodKind::Static)) {
        return true;
    }
    node.decorator_list
        .iter()
        .any(|decorator| match &decorator.expression {
            Expr::Name(name) => {
                name.id.as_str() == "staticmethod" && binders.builtin_visible("staticmethod")
            }
            Expr::Attribute(attr) => attr.attr.as_str() == "staticmethod",
            _ => false,
        })
}
