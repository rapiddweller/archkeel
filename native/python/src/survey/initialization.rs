// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Closed forms for code that runs when Python imports a scanned module (AD-1711).

use std::collections::HashSet;

use ruff_python_ast::{Expr, Stmt, StmtClassDef, StmtFunctionDef, StmtIf};

use super::binders::Binders;
use super::bound_kind::scalar_literal;
use super::class_writes::{future_annotations, may_write, ClassWrites};
use super::declared::DirectMethods;
use crate::module::Module;

pub(super) enum Scope<'a> {
    Written,
    Executed,
    /// Also admit direct stores to already written class members for violation evidence.
    CallOwner(&'a str, &'a DirectMethods),
}

pub(super) fn closed(
    module: &Module,
    binders: &Binders,
    writes: &ClassWrites,
    scope: &Scope<'_>,
) -> bool {
    // A from-import can run user code in a module with a dynamic attribute provider.
    if binders.count("__getattr__") != Some(0) {
        return false;
    }
    let mut init = Init {
        imports: Vec::new(),
        binders,
        writes,
        string_annotations: future_annotations(&module.tree),
        standard_classes: writes.annotation_classes_unchanged(),
        bases: HashSet::new(),
        scope,
    };
    module.tree.body.iter().all(|stmt| {
        if let Stmt::ClassDef(class) = stmt {
            return init.class(class);
        }
        if !init.plain(stmt, false) {
            return false;
        }
        if matches!(stmt, Stmt::Import(_) | Stmt::ImportFrom(_)) {
            init.imports.push(stmt);
        }
        true
    })
}

struct Init<'a> {
    imports: Vec<&'a Stmt>,
    binders: &'a Binders,
    writes: &'a ClassWrites,
    string_annotations: bool,
    standard_classes: bool,
    bases: HashSet<&'a str>,
    scope: &'a Scope<'a>,
}

impl<'a> Init<'a> {
    fn class(&mut self, node: &'a StmtClassDef) -> bool {
        if node.type_params.is_some() {
            return false;
        }
        let (bases, keywords) = node
            .arguments
            .as_deref()
            .map_or((&[][..], &[][..]), |args| (&*args.args, &*args.keywords));
        if !keywords.is_empty() || !node.body.iter().all(|item| self.plain(item, true)) {
            return false;
        }
        match (&*node.decorator_list, bases) {
            ([], []) => {}
            ([], [base])
                if matches!(base, Expr::Name(name) if self.bases.contains(name.id.as_str()))
                    || self.standard(base, "typing", "Protocol") => {}
            ([], [base]) => {
                return (self.standard(base, "typing", "TypedDict")
                    || self.standard(base, "enum", "StrEnum"))
                    && node.body.iter().all(|stmt| {
                        matches!(
                            stmt,
                            Stmt::Assign(_) | Stmt::AnnAssign(_) | Stmt::Expr(_) | Stmt::Pass(_)
                        )
                    });
            }
            ([decorator], []) => return self.dataclass(&decorator.expression),
            _ => return false,
        }
        // A subclass can execute code of its base even if its own body contains only `pass`.
        if self.binders.count(node.name.as_str()) == Some(1)
            && node.body.iter().all(|item| match item {
                Stmt::FunctionDef(method) => !method.name.as_str().starts_with("__"),
                Stmt::Expr(_) | Stmt::Pass(_) => true,
                _ => false,
            })
        {
            self.bases.insert(node.name.as_str());
        }
        true
    }

    fn plain(&self, stmt: &Stmt, in_class: bool) -> bool {
        match stmt {
            Stmt::Pass(_) => true,
            Stmt::Import(_) => !in_class,
            Stmt::ImportFrom(node) => {
                !in_class && node.names.iter().all(|alias| alias.name.as_str() != "*")
            }
            Stmt::Expr(node) => constant(&node.value),
            Stmt::Assign(node) => {
                (node
                    .targets
                    .iter()
                    .all(|target| matches!(target, Expr::Name(_)))
                    && constant(&node.value))
                    || (!in_class && self.class_patch(&node.targets, &node.value))
            }
            Stmt::AnnAssign(node) => {
                matches!(&*node.target, Expr::Name(_))
                    && self.annotation(&node.annotation)
                    && node.value.as_deref().is_none_or(constant)
            }
            Stmt::If(node) => self.branches(node, in_class),
            Stmt::FunctionDef(node) => self.function(node, in_class),
            _ => false,
        }
    }

    fn class_patch(&self, targets: &[Expr], value: &Expr) -> bool {
        let Scope::CallOwner(module, methods) = self.scope else {
            return false;
        };
        let [Expr::Attribute(target)] = targets else {
            return false;
        };
        let Expr::Name(class) = target.value.as_ref() else {
            return false;
        };
        let name = class.id.as_str();
        let inert = constant(value)
            || matches!(value, Expr::Lambda(node)
                if node.parameters.as_ref().is_none_or(|params|
                    params.iter().all(|param| param.default().is_none())));
        inert
            && DirectMethods::patches(methods, module, name, target.attr.as_str())
            && self.imports.iter().any(|stmt| {
                matches!(stmt, Stmt::ImportFrom(node) if node.names.iter().any(|alias|
                    alias.asname.as_ref().unwrap_or(&alias.name).as_str() == name))
            })
    }

    fn branches(&self, node: &StmtIf, in_class: bool) -> bool {
        let mut branches = std::iter::once((Some(&*node.test), &node.body)).chain(
            node.elif_else_clauses
                .iter()
                .map(|clause| (clause.test.as_ref(), &clause.body)),
        );
        branches.all(|(test, body)| {
            // A literal false branch cannot change a binding, even when its written body is unread.
            (!in_class
                && matches!(self.scope, Scope::Executed)
                && matches!(test, Some(Expr::BooleanLiteral(node)) if !node.value))
                || (!in_class
                    && test.is_some_and(|expr| self.standard(expr, "typing", "TYPE_CHECKING")))
                || (test.is_none_or(constant) && body.iter().all(|stmt| self.plain(stmt, in_class)))
        })
    }

    fn function(&self, node: &StmtFunctionDef, in_class: bool) -> bool {
        let params = &node.parameters;
        node.type_params.is_none()
            && node.decorator_list.iter().all(|decorator| {
                in_class
                    && matches!(&decorator.expression, Expr::Name(name)
                    if matches!(name.id.as_str(), "staticmethod" | "classmethod" | "property")
                        && self.binders.builtin_visible(name.id.as_str())
                        && !may_write(self.writes, name.id.as_str()))
            })
            && params.iter().all(|param| {
                param.default().is_none_or(constant)
                    && param
                        .as_parameter()
                        .annotation
                        .as_deref()
                        .is_none_or(|expr| self.annotation(expr))
            })
            && node
                .returns
                .as_deref()
                .is_none_or(|expr| self.annotation(expr))
    }

    fn annotation(&self, expr: &Expr) -> bool {
        // A standard class decorator can request a deferred annotation during import.
        self.string_annotations || matches!(expr, Expr::Name(_)) || scalar_literal(expr)
    }

    fn dataclass(&self, expr: &Expr) -> bool {
        let callee = match expr {
            Expr::Call(call)
                if call.arguments.args.is_empty()
                    && call.arguments.keywords.iter().all(|keyword| {
                        keyword
                            .arg
                            .as_ref()
                            .is_some_and(|name| matches!(name.as_str(), "slots" | "frozen"))
                            && matches!(keyword.value, Expr::BooleanLiteral(_))
                    }) =>
            {
                &call.func
            }
            Expr::Call(_) => return false,
            _ => expr,
        };
        self.standard(callee, "dataclasses", "dataclass")
    }

    fn standard(&self, expr: &Expr, provider: &str, symbol: &str) -> bool {
        if !self.standard_classes
            || self.writes.shadows(provider)
            || may_write(self.writes, provider)
            || may_write(self.writes, symbol)
        {
            return false;
        }
        let (name, qualified) = match expr {
            Expr::Name(name) => (name.id.as_str(), false),
            Expr::Attribute(attr) if attr.attr.as_str() == symbol => {
                let Expr::Name(name) = &*attr.value else {
                    return false;
                };
                (name.id.as_str(), true)
            }
            _ => return false,
        };
        self.binders.count(name) == Some(1)
            && self.imports.iter().any(|stmt| match stmt {
                Stmt::Import(node) if qualified => node.names.iter().any(|alias| {
                    alias.name.as_str() == provider
                        && alias.asname.as_ref().unwrap_or(&alias.name).as_str() == name
                }),
                Stmt::ImportFrom(node)
                    if !qualified
                        && node.level == 0
                        && node
                            .module
                            .as_ref()
                            .is_some_and(|module| module.as_str() == provider) =>
                {
                    node.names.iter().any(|alias| {
                        alias.name.as_str() == symbol
                            && alias.asname.as_ref().unwrap_or(&alias.name).as_str() == name
                    })
                }
                _ => false,
            })
    }
}

fn constant(expr: &Expr) -> bool {
    match expr {
        Expr::Tuple(node) => node.elts.iter().all(constant),
        Expr::List(node) => node.elts.iter().all(constant),
        Expr::Set(node) => node.elts.iter().all(constant),
        Expr::Dict(node) => node
            .items
            .iter()
            .all(|item| item.key.as_ref().is_some_and(constant) && constant(&item.value)),
        Expr::EllipsisLiteral(_) => true,
        _ => scalar_literal(expr),
    }
}
