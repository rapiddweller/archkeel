// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! AST extraction of non-call attribute reads, comprehension iterables, and sole local bindings
//! inside a Python function body.

use std::collections::{HashMap, HashSet};

use archkeel_facts::envelope::Target;
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId};
use archkeel_facts::vocab::{Area, EvidenceClass, MethodKind};
use archkeel_facts::{FactData, ImportFact, Record, SymbolFact};
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, ExprAttribute, ExprContext, Stmt, StmtFor, StmtFunctionDef};
use ruff_text_size::{Ranged, TextSize};

use super::super::found::Found;
use super::super::members::method_kind;
use super::super::reader::Reader;
use super::member_index::{direct_import, resolve_reexports, top_level, MemberIndex, Sym};
use crate::module::Module;
use crate::survey::binders::Binders;
use crate::survey::bound::Bound;

/// The symbols of every module by qualified name, and the plain imports that bring one.
pub(crate) struct Context {
    pub symbols: HashMap<String, Sym>,
    /// For each importing module: the name that a plain import binds to the qualified name.
    pub(super) imports: HashMap<String, HashMap<String, (String, Option<FactId>)>>,
    pub(super) members: MemberIndex,
}

impl Context {
    /// The module-level symbols of `found` and the sole plain imports of `records`
    /// (`sole` and `ambiguous` are the sets of the survey).
    pub(crate) fn collect(
        found: &[Found<'_>],
        records: &[Record<ImportFact>],
        (sole, ambiguous): (&HashSet<String>, &HashSet<String>),
        (targets, written): (&[Target], &HashSet<String>),
    ) -> Self {
        let mut symbols = HashMap::new();
        for module in found {
            for record in module.records.iter().filter(|record| top_level(record)) {
                let name = record.data.fields().qualified_name.unwrap_or_default();
                let (class, function, direct_function) = match &record.data {
                    SymbolFact::Class(_) => (true, false, None),
                    SymbolFact::Function(data) => (
                        false,
                        true,
                        (data.source_binding_unique == Some(true)
                            && !written.contains(data.module.as_str()))
                        .then(|| record.id.clone()),
                    ),
                    _ => (false, false, None),
                };
                let sym = Sym {
                    class,
                    function,
                    direct_function,
                };
                symbols.insert(name.to_owned(), sym);
            }
        }
        let mut imports = HashMap::<String, HashMap<String, _>>::new();
        let local: HashMap<_, _> = targets
            .iter()
            .filter_map(|target| match target {
                Target::Local {
                    import_id, module, ..
                } => Some((import_id, module)),
                _ => None,
            })
            .collect();
        for record in records {
            let data = record.data.data();
            let id = record.id.as_str();
            let (Some(symbol), Some(binding)) = (&data.symbol, &data.binding) else {
                continue;
            };
            if !sole.contains(id)
                || ambiguous.contains(id)
                || data.under_type_checking
                || written.contains(data.target_module.as_str())
            {
                continue;
            }
            imports
                .entry(data.source_module.as_str().to_owned())
                .or_default()
                .insert(
                    binding.clone(),
                    (
                        format!("{}.{symbol}", data.target_module.as_str()),
                        direct_import(record, &local),
                    ),
                );
        }
        resolve_reexports(&mut imports);
        let members = MemberIndex::collect(found, records, (sole, ambiguous), (targets, written));
        Context {
            symbols,
            imports,
            members,
        }
    }

    /// Attach AST-level class field annotations (including generic containers like `tuple[Line, ...]`).
    pub(crate) fn attach_class_fields(&mut self, modules: &[Module]) {
        let known_classes: HashSet<String> = self
            .symbols
            .iter()
            .filter(|&(_, sym)| sym.class)
            .map(|(name, _)| name.clone())
            .collect();
        self.members.attach_class_fields(modules, &known_classes);
    }

    /// The qualified name and the symbol that `name` means in `module`, unless `hidden` has it.
    pub(super) fn resolve(
        &self,
        name: &str,
        module: &str,
        hidden: &HashSet<String>,
    ) -> Option<(String, &Sym)> {
        if hidden.contains(name) {
            return None;
        }
        let own = format!("{module}.{name}");
        if let Some(sym) = self.symbols.get(&own) {
            return Some((own, sym));
        }
        let (target, _) = self.imports.get(module)?.get(name)?;
        Some((target.clone(), self.symbols.get(target)?))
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

/// Non-call `ExprAttribute` reads and comprehension variable sources inside one function body.
#[derive(Default)]
pub(super) struct AttributeUses<'a> {
    pub attributes: Vec<(&'a ExprAttribute, bool)>,
    pub comp_iters: HashMap<TextSize, &'a Expr>,
    callees: HashSet<usize>,
    comp_stack: Vec<(&'a str, Option<&'a Expr>)>,
    dead: bool,
}

impl<'a> AttributeUses<'a> {
    /// Collect all non-call `ExprAttribute` loads and comprehension bindings of `node`.
    pub(super) fn of(node: &'a StmtFunctionDef) -> Self {
        let mut found = Self::default();
        found.visit_body(&node.body);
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

fn never(test: &Expr) -> bool {
    match test {
        Expr::BooleanLiteral(node) => !node.value,
        Expr::NoneLiteral(_) => true,
        Expr::NumberLiteral(node) => match &node.value {
            ruff_python_ast::Number::Int(value) => value.to_string() == "0",
            ruff_python_ast::Number::Float(value) => *value == 0.0,
            ruff_python_ast::Number::Complex { .. } => false,
        },
        Expr::StringLiteral(node) => node.value.to_str().is_empty(),
        Expr::Name(node) => node.id.as_str() == "TYPE_CHECKING",
        Expr::Attribute(node) => node.attr.as_str() == "TYPE_CHECKING",
        _ => false,
    }
}

/// Parameter annotations and sole local bindings of one function body.
pub(super) struct LocalBindings<'a> {
    pub param_annotations: HashMap<&'a str, &'a Expr>,
    pub first_param: Option<&'a str>,
    pub local_annotations: HashMap<&'a str, &'a Expr>,
    pub local_values: HashMap<&'a str, &'a Expr>,
    pub loop_iters: HashMap<&'a str, &'a Expr>,
}

impl<'a> LocalBindings<'a> {
    /// Collect parameter annotations and sole top-level local/loop bindings in `node`.
    pub(super) fn of(
        node: &'a StmtFunctionDef,
        params: &HashSet<String>,
        is_method: bool,
        binders: &Binders,
    ) -> Self {
        let mut param_annotations = HashMap::new();
        let all_params = node
            .parameters
            .posonlyargs
            .iter()
            .chain(&node.parameters.args)
            .chain(&node.parameters.kwonlyargs)
            .map(|item| &item.parameter)
            .chain(node.parameters.vararg.as_deref())
            .chain(node.parameters.kwarg.as_deref());
        for param in all_params {
            if let Some(ann) = &param.annotation {
                param_annotations.insert(param.name.as_str(), &**ann);
            }
        }
        let bound = Bound::of(&node.body);
        let bound_names = bound.names();
        // An assignment can replace a parameter before the access, even inside a branch.
        param_annotations.retain(|name, _| !bound_names.contains(*name));
        let bind_receiver = is_method && !is_static_method(node, binders);
        let first_param = if bind_receiver {
            node.parameters
                .posonlyargs
                .first()
                .or_else(|| node.parameters.args.first())
                .map(|item| item.parameter.name.as_str())
                .filter(|name| !bound_names.contains(*name))
        } else {
            None
        };
        let mut local_annotations = HashMap::new();
        let mut local_values = HashMap::new();
        let mut loop_iters = HashMap::new();
        for stmt in &node.body {
            record_sole_stmt_binding(
                stmt,
                &bound,
                params,
                &mut local_annotations,
                &mut local_values,
                &mut loop_iters,
            );
        }
        Self {
            param_annotations,
            first_param,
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
