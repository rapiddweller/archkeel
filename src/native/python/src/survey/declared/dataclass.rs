// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Prove the result of a standard dataclass decorator, including class recreation for slots.

use super::shape_names::Hidden;
use super::standard::Reader;
use crate::module::Module;
use crate::survey::annotation_forms::inert_annotation;
use crate::survey::bound::Bound;
use crate::survey::class_writes::ClassWrites;
use archkeel_facts::envelope::Target;
use archkeel_facts::{ImportFact, Record};
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Decorator, Expr, Stmt, StmtClassDef};
use std::collections::{HashMap, HashSet};

pub(super) fn intact(
    modules: &[Module],
    targets: &[Target],
    writes: &ClassWrites,
    imports: &[Record<ImportFact>],
    sets: (&HashSet<String>, &HashSet<String>),
) -> bool {
    let Some(bindings) = dataclass_bindings(targets, imports, sets) else {
        return false;
    };
    for module in modules {
        let Some(names) = bindings.get(module.name.as_str()) else {
            continue;
        };
        let mut uses = DataclassUses {
            names,
            exposed: false,
        };
        uses.visit_body(&module.tree.body);
        if uses.exposed || names.keys().any(|name| writes.can_write(name)) {
            return false;
        }
    }
    true
}

#[derive(PartialEq, Eq)]
enum DataclassBinding {
    Module,
    Factory,
}

type Bindings<'a> = HashMap<&'a str, DataclassBinding>;

fn dataclass_bindings<'a>(
    targets: &[Target],
    imports: &'a [Record<ImportFact>],
    (sole, ambiguous): (&HashSet<String>, &HashSet<String>),
) -> Option<HashMap<&'a str, Bindings<'a>>> {
    let standard: HashSet<_> = targets
        .iter()
        .filter_map(|target| match target {
            Target::Builtin { name, .. } if name == "dataclasses" => Some(target.import_id()),
            _ => None,
        })
        .collect();
    let mut bindings = HashMap::<_, Bindings>::new();
    for record in imports {
        let data = record.payload().data();
        if data.target_module.as_str() != "dataclasses" {
            continue;
        }
        let id = record.fact_id().as_str();
        if !standard.contains(record.fact_id())
            || !data.module_level_import
            || data.under_type_checking
            || data.relative_level != 0
            || !sole.contains(id)
            || ambiguous.contains(id)
        {
            return None;
        }
        let kind = match data.symbol.as_deref() {
            None => DataclassBinding::Module,
            Some("dataclass") => DataclassBinding::Factory,
            Some("KW_ONLY" | "field" | "replace" | "fields" | "asdict" | "is_dataclass") => {
                continue
            }
            _ => return None,
        };
        bindings
            .entry(data.source_module.as_str())
            .or_default()
            .insert(data.binding.as_deref()?, kind);
    }
    Some(bindings)
}

// An escaped module or function exposes the globals that dataclass reads.
struct DataclassUses<'a> {
    names: &'a Bindings<'a>,
    exposed: bool,
}

impl<'a> Visitor<'a> for DataclassUses<'_> {
    fn visit_decorator(&mut self, decorator: &'a Decorator) {
        let factory = match &decorator.expression {
            Expr::Call(call)
                if call.arguments.args.is_empty()
                    && call
                        .arguments
                        .keywords
                        .iter()
                        .all(|kw| matches!(kw.value, Expr::BooleanLiteral(_))) =>
            {
                &*call.func
            }
            expr => expr,
        };
        if !matches!(factory, Expr::Name(name) if self.names.get(name.id.as_str()) == Some(&DataclassBinding::Factory))
        {
            visitor::walk_decorator(self, decorator);
        }
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        if let Expr::Call(call) = expr {
            let direct = matches!(&*call.func, Expr::Attribute(attr)
                if matches!(attr.attr.as_str(), "fields" | "replace")
                && matches!(&*attr.value, Expr::Name(name) if self.names.get(name.id.as_str()) == Some(&DataclassBinding::Module)));
            if direct {
                self.visit_arguments(&call.arguments);
                return;
            }
        }
        self.exposed |=
            matches!(expr, Expr::Name(name) if self.names.contains_key(name.id.as_str()));
        visitor::walk_expr(self, expr);
    }
}

pub(super) fn proven(node: &StmtClassDef, deferred: bool, reader: &Reader<'_>) -> bool {
    let [decorator] = node.decorator_list.as_slice() else {
        return false;
    };
    let factory = match &decorator.expression {
        Expr::Call(call) if call.arguments.args.is_empty() => {
            if !call.arguments.keywords.iter().all(|option| {
                option
                    .arg
                    .as_ref()
                    .is_some_and(|arg| matches!(arg.as_str(), "frozen" | "slots" | "kw_only"))
                    && matches!(option.value, Expr::BooleanLiteral(_))
            }) {
                return false;
            }
            &*call.func
        }
        expr => expr,
    };
    let members = Bound::of(&node.body);
    let hidden = Hidden {
        names: members.names(),
        lazy: None,
    };
    let inert = |expr: Option<&Expr>| {
        deferred || inert_annotation(expr) || expr.is_some_and(|ty| reader.value(ty))
    };
    let fields = node.body.iter().all(|stmt| match stmt {
        Stmt::Pass(_) => true,
        Stmt::Expr(expr) => matches!(&*expr.value, Expr::StringLiteral(_)),
        Stmt::AnnAssign(field) => {
            matches!(&*field.target, Expr::Name(name) if name.id.starts_with(char::is_alphabetic))
                && inert(Some(&field.annotation))
                && field.value.as_deref().is_none_or(|value| {
                    value.is_literal_expr()
                        || matches!(value, Expr::Tuple(t) if t.elts.is_empty())
                        || reader.field_default(value, &hidden)
                })
        }
        Stmt::FunctionDef(method) => reader.method(method, deferred),
        _ => false,
    });
    fields
        && node.arguments.is_none()
        && node.type_params.is_none()
        && matches!(factory, Expr::Name(_))
        && reader.dataclass(factory)
        && super::kind::no_annotation_hooks(&members)
}
