// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! AST extraction of non-call attribute reads, comprehension iterables, and sole local bindings
//! inside a module or function body.

use std::collections::{HashMap, HashSet};

use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId};
use archkeel_facts::nested::ResultBinding;
use archkeel_facts::vocab::{Area, EvidenceClass, MethodKind};
use archkeel_facts::Record;
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, ExprAttribute, ExprContext, Stmt, StmtFor, StmtFunctionDef};
use ruff_text_size::{Ranged, TextSize};

use super::super::members::method_kind;
use super::super::reader::Reader;
use super::super::scope::{never, Stored};
use crate::survey::binders::Binders;
use crate::survey::bound::Bound;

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
    Record {
        id: FactId::new(id),
        evidence_class: EvidenceClass::Fact,
        area: Area::Source,
        title,
        subjects,
        evidence_ids: vec![EvidenceId::new(reader.evidence(node))],
        fact_ids: Vec::new(),
        data,
    }
}

/// Non-call `ExprAttribute` reads and comprehension variable sources inside one body.
#[derive(Default)]
pub(super) struct AttributeUses<'a> {
    pub attributes: Vec<(&'a ExprAttribute, bool)>,
    pub comp_iters: HashMap<TextSize, &'a Expr>,
    callees: HashSet<usize>,
    comp_stack: Vec<(&'a str, Option<&'a Expr>)>,
    dead: bool,
}

impl<'a> AttributeUses<'a> {
    /// Collect all non-call `ExprAttribute` loads and comprehension bindings of `body`.
    pub(super) fn of(body: &'a [Stmt]) -> Self {
        let mut found = Self::default();
        found.visit_body(body);
        found
    }

    fn within(&mut self, dead: bool, body: &'a [Stmt]) {
        let before = self.dead;
        self.dead |= dead;
        self.visit_body(body);
        self.dead = before;
    }

    fn comp_binding(&self, name: &str) -> Option<&'a Expr> {
        self.comp_stack
            .iter()
            .rev()
            .find(|(bound, _)| *bound == name)
            .and_then(|(_, iter)| *iter)
    }

    fn visit_comp(
        &mut self,
        generators: &'a [ruff_python_ast::Comprehension],
        visit_elts: impl FnOnce(&mut Self),
    ) {
        let saved_len = self.comp_stack.len();
        for gen in generators {
            self.visit_expr(&gen.iter);
            self.push_comp_target(&gen.target, &gen.iter);
            for cond in &gen.ifs {
                self.visit_expr(cond);
            }
        }
        visit_elts(self);
        self.comp_stack.truncate(saved_len);
    }

    fn bind_for_target(&mut self, node: &'a StmtFor) {
        if let Expr::Name(name) = &*node.target {
            if !Bound::of(&node.body).names().contains(name.id.as_str()) {
                self.push_comp_target(&node.target, &node.iter);
                return;
            }
        }
        self.mask_comp_target(&node.target);
    }

    fn push_comp_target(&mut self, target: &'a Expr, iter: &'a Expr) {
        match target {
            Expr::Name(name) => self.comp_stack.push((name.id.as_str(), Some(iter))),
            Expr::Tuple(tuple) => self.push_tuple_target(&tuple.elts),
            _ => {}
        }
    }

    fn push_tuple_target(&mut self, elts: &'a [Expr]) {
        for item in elts {
            if let Expr::Name(name) = item {
                // Tuple unpacking binds sub-items rather than `iter`'s direct element type.
                self.comp_stack.push((name.id.as_str(), None));
            }
        }
    }

    fn mask_comp_target(&mut self, target: &'a Expr) {
        match target {
            Expr::Name(name) => self.comp_stack.push((name.id.as_str(), None)),
            Expr::Tuple(tuple) => {
                for item in &tuple.elts {
                    self.mask_comp_target(item);
                }
            }
            _ => {}
        }
    }
}

impl<'a> Visitor<'a> for AttributeUses<'a> {
    fn visit_body(&mut self, body: &'a [Stmt]) {
        let before = self.dead;
        for stmt in body {
            self.visit_stmt(stmt);
            if matches!(
                stmt,
                Stmt::Return(_) | Stmt::Raise(_) | Stmt::Continue(_) | Stmt::Break(_)
            ) {
                self.dead = true;
            }
        }
        self.dead = before;
    }

    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        match stmt {
            Stmt::FunctionDef(_) | Stmt::ClassDef(_) => {}
            Stmt::If(node) => {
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
                self.visit_expr(&node.iter);
                let saved_len = self.comp_stack.len();
                self.bind_for_target(node);
                self.visit_body(&node.body);
                self.comp_stack.truncate(saved_len);
                self.visit_body(&node.orelse);
            }
            _ => visitor::walk_stmt(self, stmt),
        }
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Lambda(_) => return,
            Expr::ListComp(comp) => {
                let elt = &comp.elt;
                self.visit_comp(&comp.generators, |this| this.visit_expr(elt));
                return;
            }
            Expr::SetComp(comp) => {
                let elt = &comp.elt;
                self.visit_comp(&comp.generators, |this| this.visit_expr(elt));
                return;
            }
            Expr::Generator(comp) => {
                let elt = &comp.elt;
                self.visit_comp(&comp.generators, |this| this.visit_expr(elt));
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
                if let Expr::Attribute(attr) = &*call.func {
                    self.callees.insert(std::ptr::from_ref(attr).addr());
                }
            }
            Expr::Attribute(attr)
                if attr.ctx == ExprContext::Load
                    && !self.callees.contains(&std::ptr::from_ref(attr).addr()) =>
            {
                self.attributes.push((attr, self.dead));
            }
            Expr::Name(name) if name.ctx == ExprContext::Load => {
                if let Some(iter) = self.comp_binding(name.id.as_str()) {
                    self.comp_iters.insert(name.range().start(), iter);
                }
            }
            _ => {}
        }
        visitor::walk_expr(self, expr);
    }
}

/// Parameter annotations and sole local bindings of one body.
pub(super) struct LocalBindings<'a> {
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
