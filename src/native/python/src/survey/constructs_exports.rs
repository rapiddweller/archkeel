// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Resolves top-level bindings of construct callables exported by one module.

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, Stmt};
use std::collections::{BTreeMap, BTreeSet};

use super::{builtin_callable, Aliases};
use crate::module::Module;
use crate::survey::binders::Binders;
use crate::survey::support::Construct;
use crate::survey::value::assignment_parts;

impl Aliases {
    /// The names that this module binds at its top level to a construct callable.
    pub(in super::super) fn exports(
        &self,
        module: &Module,
        binders: &Binders,
    ) -> BTreeMap<String, BTreeSet<Construct>> {
        let mut names: BTreeMap<String, BTreeSet<Construct>> = BTreeMap::new();
        for name in &self.cast {
            names
                .entry(name.clone())
                .or_default()
                .insert(Construct::Cast);
        }
        for name in &self.loaders {
            names
                .entry(name.clone())
                .or_default()
                .insert(Construct::DynamicImport);
        }
        for (name, construct, owner, _) in &self.callable_names {
            if owner == &module.name {
                names.entry(name.clone()).or_default().insert(*construct);
            }
        }
        let mut walk = ExportWalk {
            aliases: self,
            binders,
            names: &mut names,
        };
        walk.visit_body(&module.tree.body);
        names
    }

    /// Record construct callables bound by `target = value`, including sequence destructuring.
    fn bind_target(
        &self,
        target: &Expr,
        value: &Expr,
        names: &mut BTreeMap<String, BTreeSet<Construct>>,
        binders: &Binders,
    ) {
        if let Expr::Name(name) = target {
            let constructs = self.callable_of(value, names, binders);
            insert_constructs(names, name.id.as_str(), &constructs);
            return;
        }
        let (Some(t_elts), Some(v_elts)) = (sequence_elts(target), sequence_elts(value)) else {
            return;
        };
        if let Some(rhs_star) = v_elts
            .iter()
            .position(|elt| matches!(elt, Expr::Starred(_)))
        {
            self.bind_starred_rhs(t_elts, v_elts, rhs_star, names, binders);
            return;
        }
        self.bind_exact_sequence(t_elts, v_elts, names, binders);
    }

    fn bind_starred_rhs(
        &self,
        t_elts: &[Expr],
        v_elts: &[Expr],
        rhs_star: usize,
        names: &mut BTreeMap<String, BTreeSet<Construct>>,
        binders: &Binders,
    ) {
        let lhs_star = t_elts
            .iter()
            .position(|elt| matches!(elt, Expr::Starred(_)));
        let prefix_len = rhs_star.min(lhs_star.unwrap_or(t_elts.len()));
        for (sub_target, sub_value) in t_elts[..prefix_len].iter().zip(&v_elts[..prefix_len]) {
            self.bind_target(sub_target, sub_value, names, binders);
        }
        // LHS/RHS `*` shifts indices past `prefix_len`, so any construct in `v_elts[prefix_len..]`
        // can land in any remaining non-starred target; never mis-index or drop `prefix_len..rhs_star`.
        let mut suffix_constructs = BTreeSet::new();
        for elt in &v_elts[prefix_len..] {
            self.collect_rhs_constructs(elt, names, binders, &mut suffix_constructs);
        }
        if suffix_constructs.is_empty() {
            return;
        }
        for sub_target in &t_elts[prefix_len..] {
            bind_target_names(sub_target, &suffix_constructs, names);
        }
    }

    fn collect_rhs_constructs(
        &self,
        expr: &Expr,
        names: &BTreeMap<String, BTreeSet<Construct>>,
        binders: &Binders,
        out: &mut BTreeSet<Construct>,
    ) {
        if let Expr::Starred(star) = expr {
            if let Some(elts) = sequence_elts(&star.value) {
                elts.iter()
                    .for_each(|elt| self.collect_rhs_constructs(elt, names, binders, out));
            }
            return;
        }
        out.extend(self.callable_of(expr, names, binders));
    }

    fn bind_exact_sequence(
        &self,
        t_elts: &[Expr],
        v_elts: &[Expr],
        names: &mut BTreeMap<String, BTreeSet<Construct>>,
        binders: &Binders,
    ) {
        let starred: Vec<usize> = t_elts
            .iter()
            .enumerate()
            .filter_map(|(index, elt)| matches!(elt, Expr::Starred(_)).then_some(index))
            .collect();
        match starred.as_slice() {
            [] if t_elts.len() == v_elts.len() => {
                for (sub_target, sub_value) in t_elts.iter().zip(v_elts) {
                    self.bind_target(sub_target, sub_value, names, binders);
                }
            }
            [star] if v_elts.len() + 1 >= t_elts.len() => {
                let tail = t_elts.len() - star - 1;
                for (sub_target, sub_value) in t_elts[..*star].iter().zip(&v_elts[..*star]) {
                    self.bind_target(sub_target, sub_value, names, binders);
                }
                for (sub_target, sub_value) in t_elts[*star + 1..]
                    .iter()
                    .zip(&v_elts[v_elts.len() - tail..])
                {
                    self.bind_target(sub_target, sub_value, names, binders);
                }
            }
            _ => {}
        }
    }

    /// The constructs that the value of an assignment stands for: a builtin, an alias of this module,
    /// or `typing.cast`, `importlib.import_module`, `builtins.*`, and `operator.*` by attribute.
    fn callable_of(
        &self,
        value: &Expr,
        names: &BTreeMap<String, BTreeSet<Construct>>,
        binders: &Binders,
    ) -> BTreeSet<Construct> {
        match value {
            Expr::Name(name) => {
                let id = name.id.as_str();
                let builtin = builtin_callable(id).filter(|_| binders.builtin_visible(id));
                builtin
                    .into_iter()
                    .chain(names.get(id).into_iter().flatten().copied())
                    .collect()
            }
            Expr::Attribute(node) => self.attribute_constructs(node),
            Expr::Named(node) => self.callable_of(&node.value, names, binders),
            Expr::If(node) => {
                let mut found = self.callable_of(&node.body, names, binders);
                found.extend(self.callable_of(&node.orelse, names, binders));
                found
            }
            _ => BTreeSet::new(),
        }
    }

    fn attribute_constructs(&self, node: &ruff_python_ast::ExprAttribute) -> BTreeSet<Construct> {
        let Expr::Name(base) = &*node.value else {
            return BTreeSet::new();
        };
        let base_id = base.id.as_str();
        let attr = node.attr.as_str();
        let mut found = BTreeSet::new();
        if self.typing.contains(base_id) && attr == "cast" {
            found.insert(Construct::Cast);
        }
        if self.importlib.contains(base_id) && matches!(attr, "import_module" | "__import__") {
            found.insert(Construct::DynamicImport);
        }
        if self.builtin_modules.contains(base_id) {
            found.extend(builtin_callable(attr));
        }
        if self.operator.contains(base_id) && matches!(attr, "eq" | "ne" | "contains") {
            found.insert(Construct::StringLiteralCompare);
        }
        found
    }
}

fn insert_constructs(
    names: &mut BTreeMap<String, BTreeSet<Construct>>,
    target: &str,
    constructs: &BTreeSet<Construct>,
) {
    if !constructs.is_empty() {
        names
            .entry(target.to_owned())
            .or_default()
            .extend(constructs.iter().copied());
    }
}

fn bind_target_names(
    target: &Expr,
    constructs: &BTreeSet<Construct>,
    names: &mut BTreeMap<String, BTreeSet<Construct>>,
) {
    if let Expr::Name(name) = target {
        insert_constructs(names, name.id.as_str(), constructs);
        return;
    }
    if let Some(elts) = sequence_elts(target) {
        elts.iter()
            .for_each(|elt| bind_target_names(elt, constructs, names));
    }
}

fn sequence_elts(expr: &Expr) -> Option<&[Expr]> {
    match expr {
        Expr::Tuple(node) => Some(&node.elts),
        Expr::List(node) => Some(&node.elts),
        _ => None,
    }
}

struct ExportWalk<'a> {
    aliases: &'a Aliases,
    binders: &'a Binders,
    names: &'a mut BTreeMap<String, BTreeSet<Construct>>,
}

impl<'a> Visitor<'a> for ExportWalk<'_> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        // Only module-level bindings are exported; function and class bodies bind locals/attributes.
        if matches!(stmt, Stmt::FunctionDef(_) | Stmt::ClassDef(_)) {
            return;
        }
        // Walk RHS and target sub-expressions before binding targets so `a, b = (c := hasattr), c` sees `c`.
        visitor::walk_stmt(self, stmt);
        if let Some((targets, Some(value))) = assignment_parts(stmt) {
            for target in targets {
                self.aliases
                    .bind_target(target, value, self.names, self.binders);
            }
        }
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        // A lambda body introduces a local scope; walrus bindings inside it are not module exports.
        if matches!(expr, Expr::Lambda(_)) {
            return;
        }
        visitor::walk_expr(self, expr);
        if let Expr::Named(node) = expr {
            self.aliases
                .bind_target(&node.target, &node.value, self.names, self.binders);
        }
    }
}
