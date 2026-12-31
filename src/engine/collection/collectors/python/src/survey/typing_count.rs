// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read written typing positions, dynamic calls and the Any annotation inventory.

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, ExprAttribute, ExprContext, Stmt};
use ruff_text_size::{Ranged, TextSize};

use super::annotation_forms::{arguments, last, typing, Arguments, MAX_FORWARD_DEPTH};
use super::binders::Binders;
use super::hazards::comprehension_parts;
use super::module_scopes::{self, Kind, Scope};
use crate::module::Module;

pub(super) fn count(module: &Module, binders: &Binders) -> (u64, u64) {
    let unique = binders.unique();
    let imported: std::collections::HashSet<String> = module
        .tree
        .body
        .iter()
        .filter(|stmt| matches!(stmt, Stmt::Import(_)))
        .flat_map(crate::module::import_bindings)
        .filter(|name| unique.contains(name))
        .collect();
    let mut casts = std::collections::HashSet::new();
    let mut typing_modules = std::collections::HashSet::new();
    for stmt in &module.tree.body {
        match stmt {
            Stmt::ImportFrom(n) if n.level == 0 && n.module.as_deref() == Some("typing") => {
                casts.extend(
                    n.names
                        .iter()
                        .filter(|a| a.name.as_str() == "cast")
                        .map(|a| a.asname.as_ref().unwrap_or(&a.name).to_string()),
                );
            }
            Stmt::Import(n) => {
                typing_modules.extend(
                    n.names
                        .iter()
                        .filter(|a| a.name.as_str() == "typing")
                        .map(|a| a.asname.as_ref().unwrap_or(&a.name).to_string()),
                );
            }
            _ => {}
        }
    }
    let mut walk = Typing {
        scopes: vec![Scope::of(Kind::Module, &module.tree.body, None)],
        imported,
        casts,
        typing_modules,
        count: 0,
        private: 0,
        public: true,
        class: false,
        method: false,
        receiver: None,
        method_body: None,
    };
    walk.visit_body(&module.tree.body);
    (walk.count, walk.private)
}

struct Typing {
    scopes: Vec<Scope>,
    imported: std::collections::HashSet<String>,
    casts: std::collections::HashSet<String>,
    typing_modules: std::collections::HashSet<String>,
    count: u64,
    private: u64,
    public: bool,
    class: bool,
    method: bool,
    receiver: Option<String>,
    method_body: Option<(TextSize, TextSize)>,
}

impl<'a> Visitor<'a> for Typing {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        let before = self.public;
        let old_class = self.class;
        let old_method = self.method;
        let old_receiver = self.receiver.clone();
        let old_body = self.method_body;
        match stmt {
            Stmt::FunctionDef(node) => {
                self.method = self.class;
                self.class = false;
                self.receiver = node
                    .parameters
                    .posonlyargs
                    .first()
                    .or_else(|| node.parameters.args.first())
                    .map(|arg| arg.parameter.name.as_str())
                    .filter(|name| {
                        self.method
                            && node.decorator_list.is_empty()
                            && matches!(*name, "self" | "cls")
                    })
                    .map(str::to_owned);
                self.method_body = node
                    .body
                    .first()
                    .zip(node.body.last())
                    .map(|(first, last)| (first.start(), last.end()));
                self.public &= !node.name.as_str().starts_with('_');
                let all = node.parameters.iter().map(|arg| arg.as_parameter());
                let receiver = self.receiver.clone();
                for (_, parameter) in all.enumerate().filter(|(index, parameter)| {
                    !(*index == 0 && receiver.as_deref() == Some(parameter.name.as_str()))
                }) {
                    self.count +=
                        position(parameter.annotation.as_deref(), self.public, &self.scopes);
                }
                self.count += position(node.returns.as_deref(), self.public, &self.scopes);
                self.scopes.push(Scope::of(
                    Kind::Function,
                    &node.body,
                    Some(&node.parameters),
                ));
            }
            Stmt::ClassDef(node) => {
                self.public &= !node.name.as_str().starts_with('_');
                self.scopes.push(Scope::of(Kind::Class, &node.body, None));
                self.class = true;
                self.method = false;
                self.receiver = None;
                self.method_body = None;
            }
            Stmt::AugAssign(node) => {
                if let Expr::Attribute(attr) = &*node.target {
                    self.private += u64::from(self.private_read(attr));
                }
            }
            _ => {}
        }
        visitor::walk_stmt(self, stmt);
        if matches!(stmt, Stmt::FunctionDef(_) | Stmt::ClassDef(_)) {
            self.scopes.pop();
        }
        self.public = before;
        self.class = old_class;
        self.method = old_method;
        self.receiver = old_receiver;
        self.method_body = old_body;
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        if let Expr::Attribute(attr) = expr {
            if attr.ctx == ExprContext::Load {
                self.private += u64::from(self.private_read(attr));
            }
        }
        if let Expr::Call(call) = expr {
            let hit = match &*call.func {
                Expr::Name(name) => {
                    let n = name.id.as_str();
                    matches!(n, "getattr" | "eval" | "exec") || self.casts.contains(n)
                }
                Expr::Attribute(attr) => {
                    attr.attr.as_str() == "cast"
                        && matches!(&*attr.value, Expr::Name(n)
                            if self.typing_modules.contains(n.id.as_str()))
                }
                _ => false,
            };
            self.count += u64::from(hit);
        }
        if let Expr::Lambda(n) = expr {
            if let Some(p) = &n.parameters {
                self.visit_parameters(p);
            }
            self.scopes
                .push(Scope::lambda(n.parameters.as_deref(), &n.body));
            self.visit_expr(&n.body);
            self.scopes.pop();
            return;
        }
        if let Some((first, rest, _, values)) = comprehension_parts(expr) {
            self.visit_expr(&first.iter);
            self.scopes
                .push(Scope::comprehension(std::iter::once(first).chain(rest)));
            self.visit_expr(&first.target);
            first.ifs.iter().for_each(|test| self.visit_expr(test));
            rest.iter().for_each(|item| self.visit_comprehension(item));
            values.into_iter().for_each(|value| self.visit_expr(value));
            self.scopes.pop();
            return;
        }
        visitor::walk_expr(self, expr);
    }
}

impl Typing {
    fn private_read(&self, attr: &ExprAttribute) -> bool {
        let receiver_or_import = matches!(&*attr.value, Expr::Name(name)
            if (self.receiver.as_deref() == Some(name.id.as_str())
                && self.method_body.is_some_and(|(start, end)| start <= attr.start() && attr.end() <= end))
            || self.imported.contains(name.id.as_str()));
        let type_name = attr.attr.as_str() == "__name__"
            && matches!(&*attr.value, Expr::Call(call)
                if matches!(&*call.func, Expr::Name(n) if n.id.as_str() == "type")
                    && call.arguments.keywords.is_empty()
                    && matches!(call.arguments.args.as_ref(), [arg] if !arg.is_starred_expr()))
            && module_scopes::unbound(&self.scopes, "type");
        attr.attr.as_str().starts_with('_') && !receiver_or_import && !type_name
    }
}

fn position(annotation: Option<&Expr>, public: bool, scopes: &[Scope]) -> u64 {
    let Some(annotation) = annotation else {
        return u64::from(public);
    };
    let mut scan = Untyped {
        found: false,
        depth: 0,
        scopes,
    };
    scan.visit_expr(annotation);
    u64::from(scan.found)
}

struct Untyped<'s> {
    found: bool,
    depth: usize,
    scopes: &'s [Scope],
}
impl<'a> Visitor<'a> for Untyped<'_> {
    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::StringLiteral(text) => {
                if self.depth >= MAX_FORWARD_DEPTH {
                    self.found = true;
                    return;
                }
                let Ok(parsed) = crate::parse::expression(text.value.to_str()) else {
                    self.found = true;
                    return;
                };
                self.depth += 1;
                self.visit_expr(&parsed);
                self.depth -= 1;
            }
            Expr::Subscript(node) => match arguments(node, self.scopes) {
                Arguments::Literal => (),
                Arguments::Annotated(first, _) => self.visit_expr(first),
                Arguments::Types => visitor::walk_expr(self, expr),
            },
            _ => {
                self.found |= matches!(last(expr), Some("object" | "Any"))
                    || typing(expr, self.scopes, "Any");
                visitor::walk_expr(self, expr);
            }
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/survey/typing_count_tests.rs"]
mod tests;
