// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Check the attribute store separately from the receiver identity (AD-3941).

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, Stmt, StmtClassDef};
use ruff_text_size::Ranged;

use super::super::binders::Binders;
use super::super::uses_scan::Scan;
use super::state::Uses;
use crate::module::Module;

type Class<'a> = (&'a str, &'a str);

struct Unindexed<'s, 'm> {
    scan: &'s Scan<'m>,
    owner: &'m str,
    binders: &'s Binders,
    pending: &'s mut Vec<Class<'m>>,
    unknown: bool,
}

impl Unindexed<'_, '_> {
    fn base(&mut self, expr: &Expr) {
        let base = match expr {
            Expr::Subscript(node) => &*node.value,
            _ => expr,
        };
        // A computed base or local alias can supply any scanned class.
        let mut root = base;
        while let Expr::Attribute(access) = root {
            root = &access.value;
        }
        let Expr::Name(name) = root else {
            self.unknown = true;
            return;
        };
        let name = name.id.as_str();
        let count = self.binders.count(name);
        let imports = self.scan.imports.get(&(self.owner, name));
        if imports.is_some_and(|targets| {
            !targets.is_empty()
                && count == Some(targets.len())
                && targets
                    .iter()
                    .all(|(module, _)| !self.scan.modules.contains(module))
        }) {
            return;
        }
        match self.scan.class_key(self.owner, base) {
            Some(key) if count == Some(1) => self.pending.push(key),
            _ => self.unknown = true,
        }
    }
}

impl<'a> Visitor<'a> for Unindexed<'_, '_> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        visitor::walk_stmt(self, stmt);
        let Stmt::ClassDef(node) = stmt else { return };
        let key = (self.owner, node.name.as_str());
        if self
            .scan
            .classes
            .get(&key)
            .is_some_and(|class| class.start() == node.start())
        {
            return;
        }
        for base in node.bases() {
            self.base(base);
        }
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        visitor::walk_expr(self, expr);
        let Expr::Call(call) = expr else { return };
        let factory = match &*call.func {
            Expr::Name(n) => n.id.as_str() == "type",
            Expr::Attribute(a) => a.attr.as_str() == "type",
            _ => false,
        };
        if !factory || call.arguments.args.len() < 3 {
            return;
        }
        let Expr::Tuple(bases) = &call.arguments.args[1] else {
            self.unknown = true;
            return;
        };
        for base in &bases.elts {
            self.base(base);
        }
    }
}

impl<'m> Scan<'m> {
    pub(super) fn index_classes(&mut self, modules: &'m [Module], binders: &[Binders]) {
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
        self.children = children;
        let mut pending = Vec::new();
        for (module, binders) in modules.iter().zip(binders) {
            let mut walk = Unindexed {
                scan: self,
                owner: &module.name,
                binders,
                pending: &mut pending,
                unknown: false,
            };
            walk.visit_body(&module.tree.body);
            if walk.unknown {
                self.unbounded_subclasses
                    .extend(self.classes.keys().copied());
                return;
            }
        }
        // An unindexed descendant can override a store inherited from any ancestor.
        while let Some(key) = pending.pop() {
            if self.unbounded_subclasses.insert(key) {
                pending.extend(
                    self.classes[&key]
                        .bases()
                        .iter()
                        .filter_map(|base| self.class_key(key.0, base)),
                );
            }
        }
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
        let Some(node) = self.classes.get(&key) else {
            return false;
        };
        !self.children.contains_key(&key)
            && plain_body(node, attr)
            && node
                .bases()
                .iter()
                .all(|base| self.builtin(key.0, base, attr))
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
    pub(super) fn safe_store(&self, attr: &str) -> bool {
        self.scan.complete
            && self.scopes.len() == 3
            && !attr.starts_with("__")
            && self.current_class.as_deref().is_some_and(|name| {
                let key = (self.module.name.as_str(), name);
                !self.scan.unbounded_subclasses.contains(&key) && self.scan.safe_shape(key, attr)
            })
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
