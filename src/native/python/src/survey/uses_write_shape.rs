// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Check the attribute store separately from the receiver identity (AD-3941).

use ruff_python_ast::{Expr, Stmt, StmtClassDef};
use ruff_text_size::Ranged;
use std::collections::HashSet;

use super::super::uses_scan::Scan;
use super::state::Uses;
use crate::module::Module;

type Class<'a> = (&'a str, &'a str);

impl<'m> Scan<'m> {
    pub(super) fn index_classes(&mut self, modules: &'m [Module]) {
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
        for (&key, node) in &self.classes {
            for parent in node
                .bases()
                .iter()
                .filter_map(|base| self.class_key(key.0, base))
            {
                children.entry(parent).or_default().push(key);
            }
        }
        // A base can extract an override from an instance of any descendant.
        let mut pending: Vec<_> = self
            .classes
            .iter()
            .filter_map(|(&key, node)| {
                node.body
                    .iter()
                    .filter_map(Stmt::as_function_def_stmt)
                    .any(super::proof::exposes_receiver)
                    .then_some(key)
            })
            .collect();
        while let Some(key) = pending.pop() {
            if self.exposed_receivers.insert(key) {
                pending.extend(children.get(&key).into_iter().flatten().copied());
            }
        }
        self.children = children;
    }

    pub(super) fn class_key(&self, module: &str, expr: &Expr) -> Option<Class<'m>> {
        let (owner, name) = match expr {
            Expr::Name(name) => (module.to_owned(), name.id.as_str()),
            Expr::Attribute(attr) => (self.module_expr(module, &attr.value)?, attr.attr.as_str()),
            _ => return None,
        };
        let mut key = (owner.as_str(), name);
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

    fn standard(&self, owner: &str, base: &Expr) -> bool {
        let base = match base {
            Expr::Subscript(node) => &*node.value,
            _ => base,
        };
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

    fn builtin(&self, owner: &str, base: &Expr, attr: &str) -> bool {
        let Expr::Name(name) = base else { return false };
        self.bounds[owner].unbound(name.id.as_str())
            && match name.id.as_str() {
                "object" => true,
                "Exception" | "ValueError" | "RuntimeError" | "KeyError" => attr != "args",
                _ => false,
            }
    }
}

impl Uses<'_, '_> {
    pub(super) fn receiver_proven(&self, attr: &str, bounded: bool) -> bool {
        let Some(name) = self.current_class.as_deref() else {
            return false;
        };
        !self
            .scan
            .exposed_receivers
            .contains(&(self.module.name.as_str(), name))
            && (bounded
                || (self.scan.writes.sole_store(attr)
                    && self.scan.unproven.cause(&self.module.name, name).is_none()))
    }

    pub(super) fn safe_store(&self, attr: &str) -> bool {
        self.scan.complete
            && self.scopes.len() == 3
            && !attr.starts_with("__")
            && self
                .current_class
                .as_deref()
                .is_some_and(|name| self.scan.safe_shape((&self.module.name, name), attr))
    }
}

fn plain_body(node: &StmtClassDef, attr: &str) -> bool {
    node.decorator_list.is_empty()
        && node.keywords().is_empty()
        && !ruff_python_ast::helpers::any_over_body(&node.body, |expr| {
            matches!(expr, Expr::Named(n) if matches!(&*n.target, Expr::Name(t)
                if hook(t.id.as_str()) || t.id.as_str() == attr || t.id.as_str() == "__slots__"))
        })
        && node.body.iter().all(|stmt| match stmt {
            Stmt::FunctionDef(method) => {
                !hook(method.name.as_str())
                    && (method.name.as_str() != attr || method.decorator_list.is_empty())
            }
            Stmt::Assign(item) => item
                .targets
                .iter()
                .all(|target| field(target, Some(&item.value), attr)),
            Stmt::AnnAssign(item) => field(&item.target, item.value.as_deref(), attr),
            Stmt::Expr(item) => matches!(&*item.value, Expr::StringLiteral(_)),
            Stmt::Pass(_) => true,
            _ => false,
        })
}

fn hook(name: &str) -> bool {
    matches!(
        name,
        "__setattr__" | "__delattr__" | "__getattribute__" | "__init_subclass__"
    )
}

fn field(target: &Expr, value: Option<&Expr>, attr: &str) -> bool {
    let Expr::Name(name) = target else {
        return false;
    };
    let name = name.id.as_str();
    if name == "__slots__" {
        return match value {
            Some(Expr::Tuple(tuple)) => tuple.elts.iter().all(|v| other_slot(v, attr)),
            Some(Expr::List(list)) => list.elts.iter().all(|v| other_slot(v, attr)),
            Some(v) => other_slot(v, attr),
            None => false,
        };
    }
    !hook(name)
        && (name != attr
            || value.is_none_or(|v| {
                v.is_literal_expr() || matches!(v, Expr::Tuple(t) if t.elts.is_empty())
            }))
}

fn other_slot(value: &Expr, attr: &str) -> bool {
    matches!(value, Expr::StringLiteral(text) if text.value.to_str() != attr)
}
