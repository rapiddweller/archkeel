// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The written `Any` names in an annotation.

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::Expr;
use ruff_text_size::{Ranged, TextSize};

use super::super::binders::Binders;
use super::aliases::Aliases;

#[derive(Default)]
pub(super) struct Result {
    pub found: bool,
    pub unread: bool,
}

pub(super) fn inspect(
    annotation: &Expr,
    owner: &str,
    module: &str,
    aliases: &Aliases,
    binders: &Binders,
) -> Result {
    let mut walk = Walk {
        aliases,
        binders,
        owner,
        module,
        at: annotation.start(),
        result: Result::default(),
        depth: 0,
    };
    walk.visit_expr(annotation);
    walk.result
}

struct Walk<'a> {
    aliases: &'a Aliases,
    binders: &'a Binders,
    owner: &'a str,
    module: &'a str,
    at: TextSize,
    result: Result,
    depth: usize,
}

impl Walk<'_> {
    fn typing_module(&self, name: &str) -> bool {
        self.binders.count(name) == Some(1)
            && self
                .aliases
                .annotation_modules
                .iter()
                .any(|(id, owner, body)| {
                    id == name
                        && (owner == self.module
                            || owner == self.owner
                                && body.is_some_and(|body| body.contains(self.at)))
                })
    }
}

impl<'a> Visitor<'a> for Walk<'_> {
    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::StringLiteral(text) => {
                if self.depth >= 8 {
                    self.result.unread = true;
                } else if let Ok(parsed) = crate::parse::expression(text.value.to_str()) {
                    let mut nested = Walk {
                        aliases: self.aliases,
                        binders: self.binders,
                        owner: self.owner,
                        module: self.module,
                        at: self.at,
                        result: Result::default(),
                        depth: self.depth + 1,
                    };
                    nested.visit_expr(&parsed);
                    self.result.found |= nested.result.found;
                    self.result.unread |= nested.result.unread;
                } else {
                    self.result.unread = true;
                }
                return;
            }
            Expr::Subscript(node) => {
                let (literal, annotated) = match &*node.value {
                    Expr::Name(name) if self.binders.count(name.id.as_str()) == Some(1) => (
                        self.aliases.literal.contains(name.id.as_str()),
                        self.aliases.annotated.contains(name.id.as_str()),
                    ),
                    Expr::Attribute(attr) => {
                        let known = matches!(&*attr.value, Expr::Name(base)
                            if self.typing_module(base.id.as_str()));
                        (
                            known && attr.attr.as_str() == "Literal",
                            known && attr.attr.as_str() == "Annotated",
                        )
                    }
                    _ => (false, false),
                };
                let uncertain = match &*node.value {
                    Expr::Name(name) => matches!(name.id.as_str(), "Literal" | "Annotated"),
                    Expr::Attribute(attr) => matches!(attr.attr.as_str(), "Literal" | "Annotated"),
                    _ => false,
                };
                if uncertain && !literal && !annotated {
                    self.result.unread = true;
                    return;
                }
                if literal {
                    return;
                }
                if annotated {
                    if let Expr::Tuple(items) = &*node.slice {
                        if let Some(first) = items.elts.first() {
                            self.visit_expr(first);
                        }
                        return;
                    }
                }
            }
            Expr::Name(name) => {
                let id = name.id.as_str();
                if self
                    .aliases
                    .annotation_names
                    .iter()
                    .any(|(name, _, _)| name == id)
                {
                    let visible =
                        self.aliases
                            .annotation_names
                            .iter()
                            .any(|(name, owner, body)| {
                                name == id
                                    && (owner == self.module
                                        || owner == self.owner
                                            && body.is_some_and(|body| body.contains(self.at)))
                            });
                    if visible && self.binders.count(id) == Some(1) {
                        self.result.found = true;
                    } else {
                        self.result.unread = true;
                    }
                } else if id == "Any" {
                    if self.aliases.annotation_star && self.binders.names_any(expr) {
                        self.result.found = true;
                    } else {
                        self.result.unread = true;
                    }
                } else if !(matches!(
                    id,
                    "int"
                        | "str"
                        | "bool"
                        | "float"
                        | "complex"
                        | "bytes"
                        | "object"
                        | "list"
                        | "dict"
                        | "tuple"
                        | "set"
                        | "frozenset"
                        | "type"
                ) && self.binders.builtin_visible(id))
                    && !self.typing_module(id)
                {
                    self.result.unread = true;
                }
            }
            Expr::Attribute(attr) if attr.attr.as_str() == "Any" => {
                if let Expr::Name(base) = &*attr.value {
                    if self.typing_module(base.id.as_str()) {
                        self.result.found = true;
                    } else {
                        self.result.unread = true;
                    }
                } else {
                    self.result.unread = true;
                }
            }
            _ => {}
        }
        visitor::walk_expr(self, expr);
    }
}
