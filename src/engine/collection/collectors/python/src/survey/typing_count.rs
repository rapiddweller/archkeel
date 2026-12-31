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

struct State {
    public: bool,
    class: bool,
    receiver: Option<String>,
    body: Option<(TextSize, TextSize)>,
}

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
                casts.extend(alias_of(&n.names, "cast"));
            }
            Stmt::Import(n) => typing_modules.extend(alias_of(&n.names, "typing")),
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
        state: State {
            public: true,
            class: false,
            receiver: None,
            body: None,
        },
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
    state: State,
}

impl<'a> Visitor<'a> for Typing {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        match stmt {
            Stmt::FunctionDef(node) => {
                let method = self.state.class;
                let receiver = node
                    .parameters
                    .posonlyargs
                    .first()
                    .or_else(|| node.parameters.args.first())
                    .map(|arg| arg.parameter.name.as_str())
                    .filter(|n| {
                        method && node.decorator_list.is_empty() && matches!(*n, "self" | "cls")
                    })
                    .map(str::to_owned);
                let method_body = node
                    .body
                    .first()
                    .zip(node.body.last())
                    .map(|(a, b)| (a.start(), b.end()));
                let public = self.state.public && !node.name.as_str().starts_with('_');
                for (_, parameter) in node
                    .parameters
                    .iter()
                    .map(|a| a.as_parameter())
                    .enumerate()
                    .filter(|(i, p)| !(*i == 0 && receiver.as_deref() == Some(p.name.as_str())))
                {
                    self.count += position(parameter.annotation.as_deref(), public, &self.scopes);
                }
                self.count += position(node.returns.as_deref(), public, &self.scopes);
                // Visit header defaults and decorators in the enclosing scope before pushing the body scope.
                if let Some((scope, body)) = module_scopes::definition(self, stmt) {
                    let next = State {
                        public,
                        class: false,
                        receiver,
                        body: method_body,
                    };
                    self.enter_scope(scope, body, next);
                }
            }
            Stmt::ClassDef(node) => {
                if let Some((scope, body)) = module_scopes::definition(self, stmt) {
                    let public = self.state.public && !node.name.as_str().starts_with('_');
                    let next = State {
                        public,
                        class: true,
                        receiver: None,
                        body: None,
                    };
                    self.enter_scope(scope, body, next);
                }
            }
            Stmt::AugAssign(node) => {
                if let Expr::Attribute(attr) = &*node.target {
                    self.private += u64::from(self.private_read(attr));
                }
                visitor::walk_stmt(self, stmt);
            }
            _ => visitor::walk_stmt(self, stmt),
        }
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
    fn enter_scope(&mut self, scope: Scope, body: &[Stmt], next: State) {
        let saved = std::mem::replace(&mut self.state, next);
        self.scopes.push(scope);
        body.iter().for_each(|stmt| self.visit_stmt(stmt));
        self.scopes.pop();
        self.state = saved;
    }

    fn private_read(&self, attr: &ExprAttribute) -> bool {
        let receiver_or_import = matches!(&*attr.value, Expr::Name(name)
            if (self.state.receiver.as_deref() == Some(name.id.as_str())
                && self.state.body.is_some_and(|(start, end)| start <= attr.start() && attr.end() <= end))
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

fn alias_of<'a>(
    names: &'a [ruff_python_ast::Alias],
    target: &'a str,
) -> impl Iterator<Item = String> + 'a {
    names
        .iter()
        .filter(move |a| a.name.as_str() == target)
        .map(|a| a.asname.as_ref().unwrap_or(&a.name).to_string())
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
