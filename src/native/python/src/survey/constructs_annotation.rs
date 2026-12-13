// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The written `Any` names in an annotation.

use std::cell::RefCell;
use std::collections::HashSet;

use crate::module::builtin_roles::{self, Role};
use crate::survey::declared::{
    shape_names::{Hidden, Names},
    shapes,
};
use archkeel_facts::type_shape::Binding;
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, ExprAttribute, ExprSubscript};
use ruff_text_size::{Ranged, TextRange, TextSize};

use super::super::annotation_forms::{self, Arguments};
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
    types: &Types<'_>,
    strict: bool,
) -> Result {
    let mut walk = Walk {
        types,
        aliases,
        binders,
        owner,
        module,
        at: annotation.start(),
        result: Result::default(),
        depth: 0,
        strict,
    };
    walk.visit_expr(annotation);
    walk.result
}

struct Walk<'a> {
    types: &'a Types<'a>,
    aliases: &'a Aliases,
    binders: &'a Binders,
    owner: &'a str,
    module: &'a str,
    at: TextSize,
    result: Result,
    depth: usize,
    /// The value of an alias: a name is proven from it, so its `|` may hold no code of the project.
    strict: bool,
}

/// A name that an import binds, with the scope of the import and the range of its body.
type Bound = (String, String, Option<TextRange>);

pub(super) struct Types<'a> {
    /// The qualified names that the project proves are no `Any`: classes, aliases, type variables.
    pub(super) checked: &'a RefCell<HashSet<String>>,
    pub(super) names: Names<'a>,
    pub(super) context: &'a crate::survey::declared::Context<'a>,
    pub(super) shadows: &'a crate::survey::hazards_split::RootShadows,
    /// The first part of the name of each scanned module.
    pub(super) scanned: &'a HashSet<String>,
}

impl Types<'_> {
    /// A source root supplies the package `root`: a scanned module has its name, or a root holds it.
    pub(super) fn supplied(&self, root: &str) -> bool {
        self.scanned.contains(root) || self.shadows.shadows(root)
    }

    pub(super) fn binding(&self, expr: &Expr, binders: &Binders) -> Option<String> {
        let root = match expr {
            Expr::Attribute(attr) => &*attr.value,
            _ => expr,
        };
        let Expr::Name(name) = root else { return None };
        // A class can supply an implicit dunder or mangle a private name into this binding.
        if name.id.starts_with('_') && name.id.contains("__") {
            return None;
        }
        if binders.annotation_count(&name.id) != Some(1) {
            return None;
        }
        match self.names.binding(expr, &Hidden::default()) {
            Binding::Defined { target, .. } | Binding::Imported { target } => Some(target),
            _ => None,
        }
    }

    /// A written generic that the survey reads: its `__class_getitem__` is no code of the project.
    pub(super) fn library_binding(&self, expr: &Expr, binders: &Binders) -> bool {
        self.binding(expr, binders)
            .is_some_and(|target| self.library(&target))
    }

    pub(super) fn type_alias(&self, expr: &Expr, binders: &Binders) -> bool {
        annotation_forms::alias_marker(expr, |marker| {
            matches!(
                self.binding(marker, binders).as_deref(),
                Some("typing.TypeAlias" | "typing_extensions.TypeAlias")
            )
        })
    }

    fn known(&self, expr: &Expr, binders: &Binders) -> bool {
        let Some(target) = self.binding(expr, binders) else {
            return false;
        };
        if self.checked.borrow().contains(&target) {
            return true;
        }
        let Some((module, symbol)) = target.rsplit_once('.') else {
            return false;
        };
        if let Some((defined, sym)) = self.context.resolve(symbol, module, &HashSet::new()) {
            if sym.plain_class || self.checked.borrow().contains(&defined) {
                return true;
            }
        }
        self.library(&target)
    }

    /// A name of another package that the survey reads: never a class of the project.
    fn library(&self, target: &str) -> bool {
        let Some((module, symbol)) = target.rsplit_once('.') else {
            return false;
        };
        let root = crate::module::first_part(target);
        if self.supplied(root) {
            return false;
        }
        if super::read_names::contains(target) {
            return true;
        }
        if shapes::collection(target).is_some() {
            return true;
        }
        matches!(
            (module, symbol),
            (
                "typing" | "typing_extensions",
                "Optional"
                    | "Union"
                    | "Callable"
                    | "ClassVar"
                    | "Final"
                    | "TypeAlias"
                    | "Self"
                    | "Never"
                    | "NoReturn"
                    | "Type"
                    | "Required"
                    | "NotRequired"
                    | "Unpack"
                    | "TypeGuard"
                    | "TypeIs"
                    | "Concatenate"
                    | "LiteralString"
                    | "SupportsIndex"
                    | "SupportsInt"
                    | "SupportsFloat"
            ) | (
                "collections.abc",
                "Callable"
                    | "Iterator"
                    | "Generator"
                    | "AsyncIterator"
                    | "AsyncIterable"
                    | "Awaitable"
                    | "Coroutine"
            ) | (
                "pathlib",
                "Path"
                    | "PurePath"
                    | "PurePosixPath"
                    | "PosixPath"
                    | "WindowsPath"
                    | "PureWindowsPath"
            ) | ("contextvars", "ContextVar")
                | ("collections", "Counter")
                | (
                    "datetime",
                    "date" | "time" | "datetime" | "timedelta" | "tzinfo"
                )
                | ("random", "Random")
        )
    }
}

impl Walk<'_> {
    /// The import of `name` is in sight of the annotation: at module level, or in its function.
    fn in_sight(&self, entries: &[Bound], name: &str) -> bool {
        entries.iter().any(|(id, owner, body)| {
            id == name
                && (owner == self.module
                    || owner == self.owner && body.is_some_and(|body| body.contains(self.at)))
        })
    }

    fn parameter(&self, name: &str) -> bool {
        self.aliases
            .parameters
            .iter()
            .any(|(id, range)| id == name && range.contains(self.at))
    }

    fn typing_module(&self, name: &str) -> bool {
        if self.parameter(name) {
            return false;
        }
        self.binders.annotation_count(name) == Some(1)
            && self.in_sight(&self.aliases.annotation_modules, name)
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
        if self.depth >= annotation_forms::MAX_FORWARD_DEPTH {
            self.result.unread = true;
            return;
        }
        let Ok(parsed) = crate::parse::expression(text) else {
            self.result.unread = true;
            return;
        };
        self.depth += 1;
        self.visit_expr(&parsed);
        self.depth -= 1;
    }

    /// Whether the subscripted value is `Literal` and whether it is `Annotated`.
    fn special(&self, value: &Expr) -> (bool, bool) {
        match value {
            Expr::Name(name)
                if !self.parameter(&name.id)
                    && self.binders.annotation_count(name.id.as_str()) == Some(1) =>
            {
                (
                    self.aliases.literal.contains(name.id.as_str()),
                    self.aliases.annotated.contains(name.id.as_str()),
                )
            }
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
        if literal {
            return false;
        }
        if annotated {
            if let Arguments::Annotated(first, _) = annotation_forms::annotated(&node.slice) {
                self.visit_expr(first);
                return false;
            }
            self.result.unread = true;
        } else if matches!(
            annotation_forms::last(&node.value),
            Some("Literal" | "Annotated")
        ) {
            self.result.unread = true;
            return false;
        }
        // A class of the project can return `Any` from `__class_getitem__`.
        if !annotated && !self.generic(&node.value) {
            self.result.unread = true;
        }
        true
    }

    fn name(&mut self, expr: &Expr, id: &str) {
        if self.parameter(id) {
            self.result.unread |= self.binders.annotation_count(id) != Some(0);
            return;
        }
        let imported = self
            .aliases
            .annotation_names
            .iter()
            .any(|(name, _, _)| name == id);
        if imported {
            let proven = self.in_sight(&self.aliases.annotation_names, id)
                && self.binders.annotation_count(id) == Some(1);
            self.settle(proven);
        } else if id == "Any" {
            self.settle(self.aliases.annotation_star && self.binders.names_any(expr));
        } else {
            let plain = (builtin_roles::has(id, Role::ANNOTATION)
                || crate::survey::call_count::builtin_exception(id))
                && self.binders.annotation_count(id) == Some(0);
            self.result.unread |= !plain && !self.types.known(expr, self.binders);
        }
    }

    /// An operand of `|` that no code of the project can handle.
    fn operand(&self, expr: &Expr) -> bool {
        match expr {
            Expr::NoneLiteral(_) | Expr::BinOp(_) | Expr::Subscript(_) => true,
            Expr::Name(_) | Expr::Attribute(_) => self.generic(expr),
            _ => false,
        }
    }

    fn generic(&self, value: &Expr) -> bool {
        if let Expr::Name(name) = value {
            let id = name.id.as_str();
            let plain = (builtin_roles::has(id, Role::ANNOTATION)
                || crate::survey::call_count::builtin_exception(id))
                && self.binders.annotation_count(id) == Some(0);
            if plain && !self.parameter(id) {
                return true;
            }
        }
        self.types.library_binding(value, self.binders)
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
                false
            }
            Expr::Attribute(_) if self.types.known(expr, self.binders) => false,
            Expr::NoneLiteral(_) | Expr::EllipsisLiteral(_) => false,
            Expr::List(_) | Expr::Tuple(_) | Expr::Starred(_) => true,
            Expr::BinOp(op) if op.op == ruff_python_ast::Operator::BitOr => {
                // A metaclass of the project can return `Any` from `__or__` or `__ror__`.
                if self.strict && !(self.operand(&op.left) && self.operand(&op.right)) {
                    self.result.unread = true;
                }
                true
            }
            _ => {
                self.result.unread = true;
                true
            }
        };
        if descend {
            visitor::walk_expr(self, expr);
        }
    }
}
