// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The walk that finds the uses of a module binding that can change the module (AD-566, #2117):
//! each use that escapes a module is kept with its kind and its place.

use archkeel_facts::vocab::RouteWithheld;
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Comprehension, Expr, ExprAttribute, ExprCall, ExprContext, Stmt};
use ruff_text_size::Ranged;

use super::super::module_scopes::{
    definition, instance_receiver, own_state_cause, resolve, unbounded_receiver, Resolved, Scope,
};
use super::super::statement;
use super::state::{Binding, Local, Site, Uses, NAMESPACE};
use crate::module::{import_bindings, Module};

impl Uses<'_, '_> {
    fn comprehension<'a>(
        &mut self,
        generators: &'a [Comprehension],
        values: [Option<&'a Expr>; 2],
    ) {
        let Some((first, rest)) = generators.split_first() else {
            return;
        };
        self.visit_expr(&first.iter);
        self.scopes.push(Scope::comprehension(generators));
        self.visit_expr(&first.target);
        for test in &first.ifs {
            self.visit_expr(test);
        }
        for generator in rest {
            self.visit_comprehension(generator);
        }
        for value in values.into_iter().flatten() {
            self.visit_expr(value);
        }
        self.scopes.pop();
    }
    fn denotes(&self, expr: &Expr) -> Vec<String> {
        match expr {
            Expr::Name(node) => {
                let kinds = self.names.get(node.id.as_str());
                kinds
                    .into_iter()
                    .flatten()
                    .filter_map(|kind| self.name(kind))
                    .collect()
            }
            Expr::Attribute(node) => self
                .denotes(&node.value)
                .into_iter()
                .map(|module| format!("{module}.{}", node.attr.as_str()))
                .filter(|child| self.scan.modules.contains(child.as_str()))
                .collect(),
            Expr::Call(call) => literal_import(call)
                .filter(|name| self.scan.modules.contains(name))
                .map(str::to_owned)
                .into_iter()
                .collect(),
            _ => Vec::new(),
        }
    }

    fn name(&self, kind: &Binding<'_>) -> Option<String> {
        match kind {
            Binding::Module(module) => Some((*module).to_owned()),
            Binding::Attribute(anchor, symbol) => self.scan.module_value(anchor, symbol, 0),
        }
    }

    fn by_import(&self, expr: &Expr) -> bool {
        let Expr::Name(node) = expr else { return false };
        self.names
            .get(node.id.as_str())
            .into_iter()
            .flatten()
            .any(|kind| matches!(kind, Binding::Attribute(..)))
    }

    fn escape(
        &mut self,
        possible: Vec<String>,
        exact: Vec<String>,
        kind: RouteWithheld,
        expr: &Expr,
    ) {
        self.found
            .modules
            .extend(possible.iter().flat_map(|name| self.scan.below(name)));
        // A literal load already has its own receipt.
        if !matches!(expr, Expr::Call(_)) {
            self.found.unmeasured.extend(
                possible
                    .iter()
                    .filter(|name| !exact.contains(name))
                    .flat_map(|name| self.scan.below(name)),
            );
        }
        let affected: Vec<_> = exact
            .iter()
            .flat_map(|name| self.scan.below(name))
            .collect();
        if affected.is_empty() {
            return;
        }
        self.record_operation(expr, kind, affected);
    }

    fn record_operation(&mut self, expr: &Expr, kind: RouteWithheld, affected: Vec<String>) {
        self.record_detailed(expr, kind, affected, None);
    }

    fn record_detailed(
        &mut self,
        expr: &Expr,
        kind: RouteWithheld,
        affected: Vec<String>,
        detail: Option<String>,
    ) {
        let id = self.module.evidence(&mut self.found.evidence, expr);
        let range = self.statement.unwrap_or_else(|| expr.range());
        let operation = statement::anchored(self.module, &self.item, &range, &mut self.digests);
        self.found.record(
            &self.module.name,
            Site {
                id,
                span: Some(Module::span(expr)),
                operation,
                detail,
            },
            kind,
            affected,
        );
    }

    fn cite_namespace_import(&mut self, stmt: &Stmt) {
        if !matches!(stmt, Stmt::ImportFrom(_)) {
            return;
        }
        let id = self.module.evidence_id(stmt);
        let key = (
            self.module.name.clone(),
            id,
            RouteWithheld::EscapedNamespace,
        );
        let Some(site) = self.found.sites.get_mut(&key) else {
            return;
        };
        site.operation = statement::anchored(self.module, &self.item, stmt, &mut self.digests);
        self.module.evidence(&mut self.found.evidence, stmt);
    }
    /// An attribute of a module binding: true when the use is decided (harmless or escaped).
    fn attribute(&mut self, node: &ExprAttribute, expr: &Expr) -> bool {
        let base = self.denotes(&node.value);
        if base.is_empty() {
            return false;
        }
        let load = node.ctx == ExprContext::Load && !NAMESPACE.contains(&node.attr.as_str());
        let child = self.denotes(expr);
        if !load {
            let kind = if node.ctx.is_load() {
                RouteWithheld::EscapedNamespace
            } else {
                RouteWithheld::EscapedWrite
            };
            if kind == RouteWithheld::EscapedWrite && !self.exact_receiver(&node.value, expr) {
                self.escape(base, Vec::new(), kind, expr);
                self.record_operation(expr, kind, Vec::new());
            } else {
                self.escape(Vec::new(), base, kind, expr);
            }
        } else if !child.is_empty() {
            self.escape(Vec::new(), child, RouteWithheld::EscapedChildModule, expr);
        }
        true
    }

    fn exact_receiver(&self, receiver: &Expr, target: &Expr) -> bool {
        let Expr::Name(name) = receiver else {
            return false;
        };
        let name = name.id.as_str();
        self.assignment_target == Some(target.range())
            && self.local.get(name) == Some(&Local::Import)
            && resolve(&self.scopes, name) == Resolved::Imported
            && matches!(
                self.names.get(name).map(Vec::as_slice),
                Some([Binding::Module(_)])
            )
    }

    fn foreign_value_write(&mut self, node: &ExprAttribute, expr: &Expr) {
        if node.ctx.is_load() {
            return;
        }
        let foreign = match &*node.value {
            Expr::Name(name) => {
                unbounded_receiver(&self.scopes, name.id.as_str())
                    && !self.fresh_instance(name.id.as_str())
            }
            Expr::List(_)
            | Expr::Tuple(_)
            | Expr::Set(_)
            | Expr::Dict(_)
            | Expr::ListComp(_)
            | Expr::SetComp(_)
            | Expr::DictComp(_)
            | Expr::Generator(_)
            | Expr::StringLiteral(_)
            | Expr::BytesLiteral(_)
            | Expr::NumberLiteral(_)
            | Expr::BooleanLiteral(_)
            | Expr::NoneLiteral(_) => false,
            _ => true,
        };
        if foreign {
            // A write on the receiver of a method of a class that is not proven own state changes no
            // module namespace: say what it is (AD-2260 rules 6 and 10).
            let receiver = matches!(&*node.value, Expr::Name(name) if instance_receiver(&self.scopes, name.id.as_str()));
            let cause = receiver.then(|| own_state_cause(&self.scopes)).flatten();
            let safe = receiver && self.safe_store(node.attr.as_str());
            if receiver && cause.is_none() && safe {
                return;
            }
            let cause = cause.or_else(|| receiver.then_some("the attribute store is not proven"));
            if safe {
                self.found
                    .receiver_writes
                    .insert(self.module.evidence_id(expr));
            }
            let detail = cause.map(|cause| format!("own-state not proven: {cause}"));
            self.record_detailed(expr, RouteWithheld::EscapedWrite, Vec::new(), detail);
        }
    }

    fn module_import(&self, name: &str) -> bool {
        let Some([binding]) = self.names.get(name).map(Vec::as_slice) else {
            return false;
        };
        self.binders.count(name) == Some(1)
            && self
                .name(binding)
                .is_some_and(|module| self.scan.modules.contains(module.as_str()))
    }

    fn learn(&mut self, stmt: &Stmt, introduced: &mut Vec<String>) {
        for name in import_bindings(stmt) {
            if self.module_import(&name) {
                introduced.push(name.clone());
                self.local.insert(name, Local::Import);
            }
        }
    }
}

impl<'a> Visitor<'a> for Uses<'_, '_> {
    fn visit_body(&mut self, body: &'a [Stmt]) {
        let mut introduced = Vec::new();
        for stmt in body {
            self.visit_stmt(stmt);
            if !self.in_class {
                self.learn(stmt, &mut introduced);
            }
        }
        for name in introduced {
            self.local.remove(&name);
        }
    }

    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        self.cite_namespace_import(stmt);
        let outer = self.statement.replace(stmt.range());
        let outer_target = self.assignment_target.take();
        if let Stmt::Assign(node) = stmt {
            if let [target] = node.targets.as_slice() {
                self.assignment_target = Some(target.range());
            }
        }
        let in_class = self.in_class;
        let entered = self.item.enter(stmt);
        // A method does not inherit the bindings of its class body.
        self.in_class |= matches!(stmt, Stmt::ClassDef(_));
        if self.scopes.len() == 1 {
            self.current_class = stmt.as_class_def_stmt().map(|node| node.name.to_string());
        }
        if let Some((mut scope, body)) = definition(self, stmt) {
            let mut bounded = None;
            let mut constructible = false;
            if let Stmt::ClassDef(node) = stmt {
                let flag = self.bounded_class(node, &scope);
                constructible = flag.is_ok() && self.constructible_class(node);
                bounded = flag.is_ok().then_some(node);
                scope.set_bounded(flag);
            }
            self.scopes.push(scope);
            self.visit_body(body);
            self.scopes.pop();
            if let Some(node) = bounded {
                self.remember_bounded(node, constructible);
            }
        } else {
            visitor::walk_stmt(self, stmt);
        }
        if entered {
            self.item.leave();
        }
        self.in_class = in_class;
        self.statement = outer;
        self.assignment_target = outer_target;
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        if self.receiver_threat(expr) {
            self.record_detailed(
                expr,
                RouteWithheld::EscapedWrite,
                Vec::new(),
                Some("a class operation can bypass instance ownership".to_owned()),
            );
        }
        match expr {
            Expr::ListComp(node) => {
                self.comprehension(&node.generators, [Some(&node.elt), None]);
                return;
            }
            Expr::SetComp(node) => {
                self.comprehension(&node.generators, [Some(&node.elt), None]);
                return;
            }
            Expr::Generator(node) => {
                self.comprehension(&node.generators, [Some(&node.elt), None]);
                return;
            }
            Expr::DictComp(node) => {
                self.comprehension(&node.generators, [node.key.as_deref(), Some(&node.value)]);
                return;
            }
            _ => {}
        }
        if let Expr::Attribute(node) = expr {
            if self.attribute(node, expr) {
                return;
            }
            self.foreign_value_write(node, expr);
        }
        let bare = self.denotes(expr);
        if !bare.is_empty() {
            let by_name = self.by_import(expr);
            let kind = if by_name {
                RouteWithheld::EscapedName
            } else {
                RouteWithheld::EscapedValue
            };
            // A load alone does not hand its result on; the loader has its own receipt.
            let exact = match expr {
                Expr::Call(_) => Vec::new(),
                Expr::Name(node) if node.ctx != ExprContext::Load => Vec::new(),
                _ => self.denotes(expr),
            };
            self.escape(bare, exact, kind, expr);
        }
        let outer = self.callee;
        self.callee = expr.as_call_expr().map(|call| call.func.range());
        visitor::walk_expr(self, expr);
        self.callee = outer;
    }
}

/// The module that `importlib.import_module("m")` or `__import__("m")` names.
fn literal_import(call: &ExprCall) -> Option<&str> {
    let name = match &*call.func {
        Expr::Name(node) => node.id.as_str(),
        Expr::Attribute(node) => node.attr.as_str(),
        _ => return None,
    };
    if name != "import_module" && name != "__import__" {
        return None;
    }
    match call.arguments.args.first()? {
        Expr::StringLiteral(text) => Some(text.value.to_str()),
        _ => None,
    }
}
