// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co. Ltd.
// SPDX-License-Identifier: MIT

//! Default pytest collection and the marker decorators that preserve a written definition.

use std::collections::{HashMap, HashSet};

use archkeel_facts::envelope::Target;
use archkeel_facts::{ImportFact, Record};
use ruff_python_ast::helpers::any_over_body;
use ruff_python_ast::{Alias, Expr, ExprContext, Stmt, StmtClassDef, StmtFunctionDef};
use ruff_text_size::{Ranged, TextSize};

use crate::module::Module;
use crate::survey::bound::Bound;

#[derive(Clone, Copy)]
enum Binding {
    Module,
    Mark,
}

#[derive(Default)]
pub(crate) struct Imports<'a>(HashMap<&'a str, HashMap<&'a str, Binding>>);

impl<'a> Imports<'a> {
    /// Use the language resolver's external import identity for marker roots.
    pub(crate) fn of(imports: &'a [Record<ImportFact>], targets: &[Target]) -> Self {
        let pytest: HashSet<_> = targets
            .iter()
            .filter_map(|target| match target {
                Target::External { import_id, package } if package.as_str() == "pytest" => {
                    Some(import_id)
                }
                _ => None,
            })
            .collect();
        let mut found = Self::default();
        for row in imports {
            let ImportFact::Import(import) = row.payload() else {
                continue;
            };
            if !pytest.contains(row.fact_id())
                || import.target_module.as_str() != "pytest"
                || !import.module_level_import
                || import.under_type_checking
            {
                continue;
            }
            let binding = match import.symbol.as_deref() {
                None => Binding::Module,
                Some("mark") => Binding::Mark,
                Some(_) => continue,
            };
            if let Some(name) = import.binding.as_deref() {
                found
                    .0
                    .entry(import.source_module.as_str())
                    .or_default()
                    .insert(name, binding);
            }
        }
        found
    }
}

pub(super) struct ModuleTests<'a> {
    markers: HashMap<&'a str, (TextSize, Binding)>,
}

impl<'a> ModuleTests<'a> {
    pub(super) fn of(
        module: &'a Module,
        bound: &Bound,
        imports: Option<&Imports<'_>>,
    ) -> Option<Self> {
        if !crate::discover::is_test_module(&module.rel) || !bound.unbound("__test__") {
            return None;
        }
        let mut markers = imports
            .and_then(|imports| imports.0.get(module.name.as_str()))
            .map_or_else(HashMap::new, |resolved| {
                marker_roots(&module.tree.body, bound, resolved)
            });
        if markers.is_empty() {
            return Some(Self { markers });
        }
        any_over_body(&module.tree.body, |expr| {
            if let Some(root) = written_attribute_root(expr) {
                markers.remove(root);
            }
            false
        });
        Some(Self { markers })
    }

    pub(super) fn function(&self, node: &StmtFunctionDef, class: Option<&Bound>) -> bool {
        node.name.as_str().starts_with("test_")
            && node
                .decorator_list
                .iter()
                .all(|decorator| self.marker(&decorator.expression, decorator.start(), class))
    }

    fn marker(&self, expr: &Expr, start: TextSize, class: Option<&Bound>) -> bool {
        let marker = match expr {
            Expr::Call(call)
                if call.arguments.keywords.is_empty()
                    && matches!(call.arguments.args.as_ref(), [only] if !marker_value(only)) =>
            {
                return false;
            }
            Expr::Call(call)
                if call
                    .arguments
                    .args
                    .iter()
                    .any(|arg| matches!(arg, Expr::Starred(_)))
                    || call.arguments.keywords.iter().any(|kw| kw.arg.is_none()) =>
            {
                return false
            }
            Expr::Call(call) => &*call.func,
            _ => expr,
        };
        let Expr::Attribute(marker) = marker else {
            return false;
        };
        if marker.attr.as_str().starts_with('_') {
            return false;
        }
        let (root, needs_module) = match &*marker.value {
            Expr::Attribute(mark) if mark.attr.as_str() == "mark" => (&*mark.value, true),
            leaf => (leaf, false),
        };
        let Expr::Name(root) = root else { return false };
        self.markers
            .get(root.id.as_str())
            .is_some_and(|(position, kind)| {
                *position < start
                    && needs_module == matches!(kind, Binding::Module)
                    && class.is_none_or(|bound| bound.unbound(root.id.as_str()))
            })
    }
}

fn marker_roots<'a>(
    body: &'a [Stmt],
    bound: &Bound,
    resolved: &HashMap<&str, Binding>,
) -> HashMap<&'a str, (TextSize, Binding)> {
    let mut markers = HashMap::new();
    for stmt in body {
        let aliases = match stmt {
            Stmt::Import(item) => &item.names,
            Stmt::ImportFrom(item) => &item.names,
            _ => continue,
        };
        for Alias { name, asname, .. } in aliases {
            let local = asname.as_ref().unwrap_or(name).as_str();
            if let Some(binding) = resolved
                .get(local)
                .filter(|_| bound.sole(local, stmt.start()))
            {
                markers.insert(local, (stmt.end(), *binding));
            }
        }
    }
    markers
}

fn written_attribute_root(expr: &Expr) -> Option<&str> {
    let Expr::Attribute(attr) = expr else {
        return None;
    };
    if !matches!(attr.ctx, ExprContext::Store | ExprContext::Del) {
        return None;
    }
    let mut root = &*attr.value;
    while let Expr::Attribute(attr) = root {
        root = &attr.value;
    }
    match root {
        Expr::Name(name) => Some(name.id.as_str()),
        _ => None,
    }
}

/// A single callable argument makes pytest apply the mark immediately and return that callable.
fn marker_value(expr: &Expr) -> bool {
    matches!(
        expr,
        Expr::StringLiteral(_)
            | Expr::NumberLiteral(_)
            | Expr::BooleanLiteral(_)
            | Expr::NoneLiteral(_)
            | Expr::Tuple(_)
            | Expr::List(_)
            | Expr::Dict(_)
            | Expr::Set(_)
    )
}

pub(super) fn test_class(node: &StmtClassDef, bound: &Bound) -> bool {
    node.name.as_str().starts_with("Test")
        && node.decorator_list.is_empty()
        && node
            .arguments
            .as_ref()
            .is_none_or(|args| args.args.is_empty() && args.keywords.is_empty())
        && ["__test__", "__init__", "__new__"]
            .iter()
            .all(|name| bound.unbound(name))
}
