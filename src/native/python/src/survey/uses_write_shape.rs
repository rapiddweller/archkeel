// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Check the attribute store separately from the receiver identity (AD-3941).

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, Stmt, StmtClassDef, StmtFunctionDef};
use ruff_text_size::Ranged;
use std::collections::HashSet;

use super::super::uses_scan::Scan;
use super::own_state::{inert_annotation, inert_header};
use super::state::Uses;
use crate::module::Module;
use crate::parse::mangled_name;

type Class<'a> = (&'a str, &'a str);

/// An outside or nested subclass has no indexed body. It cannot certify any store.
struct Inventory<'a, 'm> {
    scan: &'a Scan<'m>,
    owner: Option<&'a str>,
    closed: bool,
}

impl<'a> Visitor<'a> for Inventory<'_, '_> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        if let Stmt::ClassDef(node) = stmt {
            self.closed &= node.bases().is_empty()
                || self.owner.is_some_and(|owner| {
                    self.scan
                        .classes
                        .get(&(owner, node.name.as_str()))
                        .is_some_and(|indexed| indexed.start() == node.start())
                });
        }
        visitor::walk_stmt(self, stmt);
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        if let Expr::Call(call) = expr {
            let factory = match &*call.func {
                Expr::Name(n) => n.id.as_str() == "type",
                Expr::Attribute(a) => a.attr.as_str() == "type",
                _ => false,
            };
            if factory {
                self.closed &= matches!(call.arguments.args.as_ref(), [arg] if !arg.is_starred_expr())
                    && call.arguments.keywords.is_empty();
            }
        }
        visitor::walk_expr(self, expr);
    }
}

impl<'m> Scan<'m> {
    pub(super) fn index_classes(&mut self, modules: &'m [Module], outside: &[Module]) {
        for module in modules {
            let owner = module.name.as_str();
            for node in module
                .tree
                .body
                .iter()
                .filter_map(Stmt::as_class_def_stmt)
                .filter(|node| self.bounds[owner].sole(node.name.as_str(), node.start()))
            {
                self.classes.insert((owner, node.name.as_str()), node);
            }
        }
        let mut children = std::collections::HashMap::<_, Vec<_>>::new();
        let edges = self
            .classes
            .iter()
            .flat_map(|(&key, node)| node.bases().iter().map(move |base| (key, base)));
        for (key, base) in edges {
            let parent = self.class_key(key.0, base);
            self.complete &= matches!(base, Expr::Name(_))
                && (parent.is_some()
                    || self.builtin_name(key.0, base).is_some()
                    || self.standard(key.0, base));
            if let Some(parent) = parent {
                children.entry(parent).or_default().push(key);
            }
        }
        self.children = children;
        for (module, owner) in modules
            .iter()
            .map(|m| (m, Some(m.name.as_str())))
            .chain(outside.iter().map(|m| (m, None)))
        {
            if !self.complete {
                break;
            }
            let mut inventory = Inventory {
                scan: self,
                owner,
                closed: true,
            };
            inventory.visit_body(&module.tree.body);
            self.complete = inventory.closed;
        }
    }

    fn standard(&self, owner: &str, base: &Expr) -> bool {
        let Expr::Name(name) = base else { return false };
        let Some((module, Some(symbol))) = self.written_import(owner, name.id.as_str()) else {
            return false;
        };
        !self.modules.contains(module)
            && matches!(
                (module, symbol),
                ("abc", "ABC")
                    | ("contextlib", "AbstractContextManager")
                    | ("typing", "Generic" | "Protocol")
            )
    }

    pub(super) fn class_key(&self, module: &str, expr: &Expr) -> Option<Class<'m>> {
        let (owner, name) = match expr {
            Expr::Name(name) => (module.to_owned(), name.id.as_str()),
            Expr::Attribute(attr) => (self.module_expr(module, &attr.value)?, attr.attr.as_str()),
            _ => return None,
        };
        self.class_origin(&owner, name)
    }

    pub(super) fn class_origin(&self, owner: &str, name: &str) -> Option<Class<'m>> {
        let mut key = (owner, name);
        for _ in 0..=self.modules.len() {
            if let Some(&node) = self.classes.get(&key) {
                return Some((*self.modules.get(key.0)?, node.name.as_str()));
            }
            let (target, symbol) = self.written_import(key.0, key.1)?;
            key = (target, symbol?);
        }
        None
    }

    fn module_expr(&self, module: &str, expr: &Expr) -> Option<String> {
        match expr {
            Expr::Name(name) => {
                let (owner, symbol) = self.written_import(module, name.id.as_str())?;
                match symbol {
                    Some(symbol) => self.module_value(owner, symbol, 0),
                    None => Some(owner.to_owned()),
                }
            }
            Expr::Attribute(attr) => {
                let parent = self.module_expr(module, &attr.value)?;
                self.module_value(&parent, attr.attr.as_str(), 0)
            }
            _ => None,
        }
    }

    fn safe_shape(&self, key: Class<'_>, attr: &str) -> bool {
        let mut receivers = vec![key];
        let mut checked = HashSet::new();
        let mut seen = HashSet::new();
        while let Some(receiver) = receivers.pop() {
            if !seen.insert(receiver) {
                continue;
            }
            if !self.chain(receiver, attr, &mut checked, &mut HashSet::new()) {
                return false;
            }
            if let Some(children) = self.children.get(&receiver) {
                receivers.extend(children);
            }
        }
        true
    }

    fn chain<'a>(
        &'a self,
        key: Class<'a>,
        attr: &str,
        checked: &mut HashSet<Class<'a>>,
        path: &mut HashSet<Class<'a>>,
    ) -> bool {
        if checked.contains(&key) {
            return true;
        }
        // Bound recursion even on hostile source. A completed diamond arm is not a cycle.
        if path.len() >= 64 || !path.insert(key) {
            return false;
        }
        let Some(node) = self.classes.get(&key) else {
            return false;
        };
        if !plain_body(node, attr)
            || !node.bases().iter().all(|base| {
                self.builtin(key.0, base, attr)
                    || self.standard(key.0, base)
                    || self
                        .class_key(key.0, base)
                        .is_some_and(|parent| self.chain(parent, attr, checked, path))
            })
        {
            return false;
        }
        path.remove(&key);
        checked.insert(key);
        true
    }

    fn builtin(&self, owner: &str, base: &Expr, attr: &str) -> bool {
        self.builtin_name(owner, base)
            .is_some_and(|name| name == "object" || attr != "args")
    }

    fn builtin_name<'a>(&self, owner: &str, base: &'a Expr) -> Option<&'a str> {
        let name = base.as_name_expr()?.id.as_str();
        (self.bounds[owner].unbound(name)
            && matches!(
                name,
                "object" | "Exception" | "ValueError" | "RuntimeError" | "KeyError"
            ))
        .then_some(name)
    }
}

impl Uses<'_, '_> {
    pub(super) fn receiver_proven(&self, attr: &str, bounded: bool) -> bool {
        let Some(name) = self.current_class.as_deref() else {
            return false;
        };
        bounded
            || (self.scan.writes.sole_store(attr)
                && self.scan.unproven.cause(&self.module.name, name).is_none())
    }

    pub(super) fn safe_store(&self, attr: &str) -> bool {
        self.scan.complete
            && self.scopes.len() == 3
            && !attr.starts_with("__")
            && self.current_class.as_deref().is_some_and(|name| {
                self.scan
                    .safe_shape((&self.module.name, name), &mangled_name(name, attr))
            })
    }
}

fn plain_body(node: &StmtClassDef, attr: &str) -> bool {
    node.decorator_list.is_empty()
        && node.keywords().is_empty()
        && node.type_params.is_none()
        && node.body.iter().all(|stmt| match stmt {
            Stmt::FunctionDef(method) => {
                let name = method.name.as_str();
                (name == "__init__" || !name.starts_with("__") || !name.ends_with("__"))
                    && mangled_name(node.name.as_str(), name) != attr
                    && plain_method(method)
            }
            Stmt::Expr(item) => matches!(&*item.value, Expr::StringLiteral(_)),
            Stmt::Pass(_) => true,
            _ => false,
        })
}

fn plain_method(method: &StmtFunctionDef) -> bool {
    let Some(first) = method
        .parameters
        .posonlyargs
        .first()
        .or(method.parameters.args.first())
    else {
        return false;
    };
    let receiver = &first.parameter.name.id;
    let field = |expr: &Expr| {
        matches!(expr, Expr::Attribute(a)
        if !a.attr.as_str().starts_with("__") && matches!(&*a.value, Expr::Name(n) if n.id == *receiver))
    };
    let value = |expr: &Expr| {
        expr.is_literal_expr()
            || matches!(expr, Expr::Name(n)
        if n.id != *receiver && method.parameters.iter().any(|p| p.name().id == n.id))
    };
    !method.is_async
        && method.decorator_list.is_empty()
        && inert_header(method)
        && !receiver.as_str().starts_with("__")
        && method.body.iter().all(|stmt| match stmt {
            Stmt::Pass(_) => true,
            Stmt::Return(r) => r.value.as_deref().is_none_or(value),
            Stmt::Assign(a) => matches!(a.targets.as_slice(), [t] if field(t)) && value(&a.value),
            Stmt::AnnAssign(a) => {
                field(&a.target)
                    && inert_annotation(Some(&a.annotation))
                    && a.value.as_deref().is_some_and(value)
            }
            Stmt::AugAssign(a) => field(&a.target) && value(&a.value),
            Stmt::Expr(e) => match &*e.value {
                Expr::StringLiteral(_) => true,
                Expr::Call(c) => {
                    field(&c.func)
                        && c.arguments.args.iter().all(value)
                        && c.arguments.keywords.is_empty()
                }
                _ => false,
            },
            _ => false,
        })
}
