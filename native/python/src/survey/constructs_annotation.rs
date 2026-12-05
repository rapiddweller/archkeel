// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The written `Any` names in an annotation.

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, ExprAttribute, ExprSubscript};
use ruff_text_size::{Ranged, TextRange, TextSize};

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

/// A name that an import binds, with the scope of the import and the range of its body.
type Bound = (String, String, Option<TextRange>);

/// The builtin types that an annotation can name without hiding an `Any`.
const PLAIN: [&str; 13] = [
    "int",
    "str",
    "bool",
    "float",
    "complex",
    "bytes",
    "object",
    "list",
    "dict",
    "tuple",
    "set",
    "frozenset",
    "type",
];

impl Walk<'_> {
    /// The import of `name` is in sight of the annotation: at module level, or in its function.
    fn in_sight(&self, entries: &[Bound], name: &str) -> bool {
        entries.iter().any(|(id, owner, body)| {
            id == name
                && (owner == self.module
                    || owner == self.owner && body.is_some_and(|body| body.contains(self.at)))
        })
    }

    fn typing_module(&self, name: &str) -> bool {
        self.binders.count(name) == Some(1) && self.in_sight(&self.aliases.annotation_modules, name)
    }

    /// Record a proof of `Any`, or a form that the survey cannot read.
    fn settle(&mut self, proven: bool) {
        if proven {
            self.result.found = true;
        } else {
            self.result.unread = true;
        }
    }

    fn string(&mut self, text: &str) {
        if self.depth >= 8 {
            self.result.unread = true;
            return;
        }
        let Ok(parsed) = crate::parse::expression(text) else {
            self.result.unread = true;
            return;
        };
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
    }

    /// Whether the subscripted value is `Literal` and whether it is `Annotated`.
    fn special(&self, value: &Expr) -> (bool, bool) {
        match value {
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
        }
    }

    /// True when the walk goes on into the children of the subscript.
    fn subscript(&mut self, node: &ExprSubscript) -> bool {
        let (literal, annotated) = self.special(&node.value);
        let uncertain = match &*node.value {
            Expr::Name(name) => matches!(name.id.as_str(), "Literal" | "Annotated"),
            Expr::Attribute(attr) => matches!(attr.attr.as_str(), "Literal" | "Annotated"),
            _ => false,
        };
        if uncertain && !literal && !annotated {
            self.result.unread = true;
            return false;
        }
        if literal {
            return false;
        }
        let (true, Expr::Tuple(items)) = (annotated, &*node.slice) else {
            return true;
        };
        if let Some(first) = items.elts.first() {
            self.visit_expr(first);
        }
        false
    }

    fn name(&mut self, expr: &Expr, id: &str) {
        let imported = self
            .aliases
            .annotation_names
            .iter()
            .any(|(name, _, _)| name == id);
        if imported {
            let proven = self.in_sight(&self.aliases.annotation_names, id)
                && self.binders.count(id) == Some(1);
            self.settle(proven);
        } else if id == "Any" {
            self.settle(self.aliases.annotation_star && self.binders.names_any(expr));
        } else {
            let plain = PLAIN.contains(&id) && self.binders.builtin_visible(id);
            self.result.unread |= !plain && !self.typing_module(id);
        }
    }

    fn any_attribute(&mut self, attr: &ExprAttribute) {
        let Expr::Name(base) = &*attr.value else {
            self.result.unread = true;
            return;
        };
        self.settle(self.typing_module(base.id.as_str()));
    }
}

impl<'a> Visitor<'a> for Walk<'_> {
    fn visit_expr(&mut self, expr: &'a Expr) {
        let descend = match expr {
            Expr::StringLiteral(text) => {
                self.string(text.value.to_str());
                false
            }
            Expr::Subscript(node) => self.subscript(node),
            Expr::Name(name) => {
                self.name(expr, name.id.as_str());
                true
            }
            Expr::Attribute(attr) if attr.attr.as_str() == "Any" => {
                self.any_attribute(attr);
                true
            }
            _ => true,
        };
        if descend {
            visitor::walk_expr(self, expr);
        }
    }
}
