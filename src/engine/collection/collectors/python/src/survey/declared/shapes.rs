// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The shape of each written type of a signature (AD-550): the annotation of a parameter and the
//! return annotation of each function and method that has a record.
//!
//! The shape is read from the syntax. It keeps no text that the model must parse, and it states a
//! binding only when `shape_names` proves it. A form that the collector does not model (a call, a
//! callable type, a list of types) is `Unreadable` and a user generic is `Applied`: the model reads
//! both as a named gap and never as a plain type.

use crate::module::builtin_roles::{self, Role};
use std::collections::{HashMap, HashSet};

use archkeel_facts::ids::ModuleName;
use archkeel_facts::type_shape::{Binding, Family, TypeShape, Unreadable};
use archkeel_facts::{ImportFact, Record};
use ruff_python_ast::{Expr, Number, Operator, UnaryOp};

use super::operands::COLLECTIONS;
use super::shape_names::{Hidden, Lazy, Names};
use crate::module::Module;
use crate::survey::binders::Binders;
use crate::survey::class_writes::{future_annotations, ClassWrites};
use crate::survey::imports::Collected;

/// The deepest type expression that the reader follows.
const MAX_DEPTH: u32 = 24;

/// The special forms of `typing` that the shape normalizes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Form {
    Optional,
    Union,
    Annotated,
    Literal,
    Any,
}

fn form(target: &str) -> Option<Form> {
    let (module, name) = target.rsplit_once('.')?;
    if module != "typing" && module != "typing_extensions" {
        return None;
    }
    Some(match name {
        "Optional" => Form::Optional,
        "Union" => Form::Union,
        "Annotated" => Form::Annotated,
        "Literal" => Form::Literal,
        "Any" => Form::Any,
        _ => return None,
    })
}

/// The reader of the written types of one module.
pub(super) struct Shaper<'a> {
    pub(super) names: &'a Names<'a>,
    module: &'a Module,
    standard_modules: &'a HashSet<String>,
    writes: Option<&'a ClassWrites>,
    /// On Python 3.14 without `from __future__ import annotations`: the stores that can give a
    /// class namespace a name after its statement (#1523).
    pub(super) lazy: Option<&'a ClassWrites>,
}

impl Shaper<'_> {
    fn standard<'a>(&self, binding: &'a Binding) -> Option<&'a str> {
        match binding {
            Binding::Builtin { target } => Some(target),
            Binding::Imported { target } => {
                let (module, name) = target.rsplit_once('.')?;
                (self.standard_modules.contains(module) && self.writes?.intact(name))
                    .then_some(target.strip_prefix("builtins.").unwrap_or(target))
            }
            _ => None,
        }
    }

    pub(super) fn class_scope<'a>(
        &'a self,
        bound: &crate::survey::bound::Bound,
        slots: Option<&'a HashSet<String>>,
    ) -> Hidden<'a> {
        Hidden {
            names: bound.names(),
            lazy: self.lazy.map(|writes| Lazy { slots, writes }),
        }
    }

    pub(super) fn position(&self, annotation: Option<&Expr>, hidden: &Hidden<'_>) -> TypeShape {
        annotation.map_or(TypeShape::Unannotated {}, |expr| {
            self.shape(expr, hidden, 0)
        })
    }

    pub(super) fn shape(&self, expr: &Expr, hidden: &Hidden<'_>, depth: u32) -> TypeShape {
        if depth > MAX_DEPTH {
            return unreadable(String::new(), Unreadable::TooDeep);
        }
        let Some(text) = self.module.source_of(expr).map(str::to_owned) else {
            return unreadable(String::new(), Unreadable::TextUnwritable);
        };
        match expr {
            Expr::NoneLiteral(_) => TypeShape::Nothing {},
            Expr::StringLiteral(node) => self.quoted(node.value.to_str(), text, hidden),
            Expr::Name(_) | Expr::Attribute(_) => self.named(expr, text, hidden),
            Expr::Subscript(node) => self.applied(&node.value, &node.slice, text, hidden, depth),
            Expr::BinOp(node) if node.op == Operator::BitOr => {
                let mut arms = Vec::new();
                self.arms(expr, hidden, depth, &mut arms);
                TypeShape::Union { text, arms }
            }
            _ => unreadable(text, Unreadable::NotATypeForm),
        }
    }

    /// The arms of a chain `A | B | C`, flattened.
    fn arms(&self, expr: &Expr, hidden: &Hidden<'_>, depth: u32, out: &mut Vec<TypeShape>) {
        match expr {
            Expr::BinOp(node) if node.op == Operator::BitOr => {
                self.arms(&node.left, hidden, depth + 1, out);
                self.arms(&node.right, hidden, depth + 1, out);
            }
            other => out.push(self.shape(other, hidden, depth + 1)),
        }
    }

    /// A string annotation. Only a builtin that no statement hides reads as itself, as in
    /// release 4.0.1; any other string is a forward reference that nothing here resolves.
    fn quoted(&self, value: &str, text: String, hidden: &Hidden<'_>) -> TypeShape {
        let word = value.trim();
        if (builtin_roles::has(word, Role::PRIMITIVE) || word == "object")
            && matches!(self.names.name(word, hidden), Binding::Builtin { .. })
        {
            return builtin(word, text);
        }
        TypeShape::Forward { text }
    }

    fn named(&self, expr: &Expr, text: String, hidden: &Hidden<'_>) -> TypeShape {
        let binding = self.names.binding(expr, hidden);
        match self.standard(&binding) {
            Some(target) if builtin_roles::has(target, Role::PRIMITIVE) => builtin(target, text),
            Some("object") => builtin("object", text),
            Some(target) => {
                if form(target) == Some(Form::Any) {
                    return TypeShape::Dynamic {
                        name: "Any".to_owned(),
                        text,
                    };
                }
                match collection(target) {
                    Some((family, name)) => TypeShape::Collection {
                        text,
                        family,
                        name,
                        args: Vec::new(),
                        open_end: family == Family::Tuple,
                    },
                    None => TypeShape::Named { text, binding },
                }
            }
            _ => TypeShape::Named { text, binding },
        }
    }

    fn applied(
        &self,
        head: &Expr,
        slice: &Expr,
        text: String,
        hidden: &Hidden<'_>,
        depth: u32,
    ) -> TypeShape {
        let args: Vec<&Expr> = match slice {
            Expr::Tuple(node) => node.elts.iter().collect(),
            other => vec![other],
        };
        let binding = match head {
            Expr::Name(_) | Expr::Attribute(_) => Some(self.names.binding(head, hidden)),
            _ => None,
        };
        let target = binding.as_ref().and_then(|b| self.standard(b));
        let shapes = |items: &[&Expr]| -> Vec<TypeShape> {
            items
                .iter()
                .map(|item| self.shape(item, hidden, depth + 1))
                .collect()
        };
        if let Some(found) = target.and_then(form) {
            match (found, args.as_slice()) {
                (Form::Optional, [one]) => {
                    let arms = vec![self.shape(one, hidden, depth + 1), TypeShape::Nothing {}];
                    return TypeShape::Union { text, arms };
                }
                (Form::Union, items) if !items.is_empty() => {
                    return TypeShape::Union {
                        text,
                        arms: shapes(items),
                    };
                }
                (Form::Annotated, [first, _, ..]) => {
                    return TypeShape::Annotated {
                        text,
                        inner: Box::new(self.shape(first, hidden, depth + 1)),
                    };
                }
                (Form::Literal, items) if !items.is_empty() => {
                    let plain = items.iter().all(|item| plain_constant(item));
                    return TypeShape::Literal { text, plain };
                }
                _ => {}
            }
        }
        if let Some((family, name)) = target.and_then(collection) {
            let open_end =
                family == Family::Tuple && matches!(args.as_slice(), [_, Expr::EllipsisLiteral(_)]);
            let counted = if open_end { &args[..1] } else { &args };
            if counted.is_empty()
                || counted
                    .iter()
                    .any(|item| matches!(item, Expr::EllipsisLiteral(_)))
                    && !open_end
            {
                return unreadable(text, Unreadable::NotATypeForm);
            }
            return TypeShape::Collection {
                text,
                family,
                name,
                args: shapes(counted),
                open_end,
            };
        }
        let head_shape = self.shape(head, hidden, depth + 1);
        TypeShape::Applied {
            text,
            head: Box::new(head_shape),
            args: shapes(&args),
        }
    }
}

pub(in crate::survey) fn collection(target: &str) -> Option<(Family, String)> {
    let (_, family) = COLLECTIONS.iter().find(|(name, _)| *name == target)?;
    let name = match target {
        "list" | "typing.List" | "typing_extensions.List" => "list",
        "set" | "typing.Set" => "set",
        "dict" | "typing.Dict" | "typing_extensions.Dict" => "map",
        "tuple" | "typing.Tuple" => "tuple",
        _ => target.rsplit('.').next()?,
    };
    Some((*family, name.to_owned()))
}

fn plain_constant(expr: &Expr) -> bool {
    match expr {
        Expr::StringLiteral(_)
        | Expr::BytesLiteral(_)
        | Expr::BooleanLiteral(_)
        | Expr::NoneLiteral(_) => true,
        Expr::NumberLiteral(node) => matches!(node.value, Number::Int(_)),
        Expr::UnaryOp(node) => {
            node.op == UnaryOp::USub
                && matches!(&*node.operand, Expr::NumberLiteral(inner) if matches!(inner.value, Number::Int(_)))
        }
        _ => false,
    }
}

pub(super) fn builtin(name: &str, text: String) -> TypeShape {
    if name == "object" {
        TypeShape::Dynamic {
            text,
            name: name.to_owned(),
        }
    } else {
        let name = match name {
            "str" => "text",
            "int" => "integer",
            "float" => "number",
            other => other,
        };
        TypeShape::Primitive {
            text,
            name: name.to_owned(),
        }
    }
}

fn unreadable(text: String, cause: Unreadable) -> TypeShape {
    TypeShape::Unreadable { text, cause }
}

/// The import records of each module, by the name of the module.
pub(in crate::survey) fn imports_by_module(
    imports: &[Record<ImportFact>],
) -> HashMap<&str, Vec<&Record<ImportFact>>> {
    let mut by_module: HashMap<&str, Vec<&Record<ImportFact>>> = HashMap::new();
    for record in imports {
        let source = ModuleName::as_str(&ImportFact::data(record.payload()).source_module);
        by_module.entry(source).or_default().push(record);
    }
    by_module
}

/// The bindings that the written types of one module read.
pub(in crate::survey) fn module_names<'a>(
    module: &'a Module,
    binders: &'a Binders,
    bound: &'a crate::survey::bound::Bound,
    by_module: &HashMap<&str, Vec<&Record<ImportFact>>>,
    collected: &Collected,
) -> Names<'a> {
    let own = HashMap::get(by_module, String::as_str(&module.name));
    let records = own.map_or(&[][..], Vec::as_slice);
    Names::of((&module.name, bound), binders, records, collected)
}

impl<'a> Shaper<'a> {
    /// The reader of the written types of `module`: on Python 3.14 a method annotation reads
    /// the class namespace, unless the module makes its annotations strings (#1523).
    pub(super) fn of(
        names: &'a Names<'a>,
        writes: Option<(&'a ClassWrites, bool)>,
        standard_modules: &'a HashSet<String>,
        module: &'a Module,
    ) -> Self {
        let lazy = writes.and_then(|(stores, lazy)| {
            (lazy && !future_annotations(&module.tree)).then_some(stores)
        });
        Shaper {
            names,
            module,
            standard_modules,
            writes: writes.map(|(stores, _)| stores),
            lazy,
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/survey/declared/shapes_tests.rs"]
mod tests;
