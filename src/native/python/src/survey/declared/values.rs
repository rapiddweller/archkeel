// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The module values that one plain statement binds (AD-520, rule 8): a constant
//! (`NAME = 1`) and a type alias (`NAME: TypeAlias = other`). Release 4.0.1 admits these two as
//! `static_constant` and `type_alias`. AD-3523 adds closed frozen sets of enum literals.

use std::collections::{HashMap, HashSet};

use archkeel_facts::data::ValueData;
use archkeel_facts::envelope::Target;
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId};
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::{Area, SymbolCategory};
use archkeel_facts::{ImportFact, Record, SymbolFact};
use ruff_python_ast::{Expr, Operator, Stmt};
use ruff_text_size::Ranged;

use super::kind::{imported, Project, Reading, ROUNDS};
use super::reader::{header, Reader};
use super::Found;
use crate::module::builtin_roles::{self, Role};
use crate::module::plain_name;
use crate::survey::bound::Bound;

type Name = (String, String);

/// Only a proven declaration can supply a type to a different module.
fn index_imports(
    project: &mut Project,
    imports: &[Record<ImportFact>],
    targets: &[Target],
) -> HashMap<Name, Vec<Name>> {
    let mut pending = HashMap::new();
    for (record, target) in imports.iter().zip(targets) {
        let data = record.payload().data();
        let module = data.target_module.as_str();
        if matches!(target, Target::Builtin { .. } | Target::External { .. }) {
            project.external.insert(module.to_owned());
            continue;
        }
        let (Target::Local { .. }, Some(name), Some(symbol)) =
            (target, &data.binding, &data.symbol)
        else {
            continue;
        };
        if !data.module_level_import
            || data.under_type_checking
            || data.written_binding != Some(true)
            || data.source_binding_unique != Some(true)
        {
            continue;
        }
        let local = (data.source_module.as_str().to_owned(), name.clone());
        if project.class(module, symbol).is_some() {
            project.imported_types.insert(local);
        } else {
            pending
                .entry((module.to_owned(), symbol.clone()))
                .or_insert_with(Vec::new)
                .push(local);
        }
    }
    pending
}

/// Retry only readers of newly proven aliases. Cycles without a declaration stay open.
pub(in crate::survey) fn with_aliases<'a>(
    mut project: Project,
    modules: &'a [crate::module::Module],
    imports: &[Record<ImportFact>],
    targets: &[Target],
    mut read: impl FnMut(usize, &Project) -> Found<'a>,
) -> Vec<Found<'a>> {
    let mut pending = index_imports(&mut project, imports, targets);
    let mut found: Vec<_> = (0..modules.len())
        .map(|index| read(index, &project))
        .collect();
    for _ in 0..ROUNDS {
        let mut changed = HashSet::new();
        for record in found.iter().flat_map(|item| &item.records) {
            let SymbolFact::TypeAlias(data) = record.payload() else {
                continue;
            };
            let key = (data.module.as_str().to_owned(), data.name.clone());
            for binding in pending.remove(&key).into_iter().flatten() {
                changed.insert(binding.0.clone());
                project.imported_types.insert(binding);
            }
        }
        if changed.is_empty() {
            break;
        }
        for (module, item) in modules.iter().zip(&mut found) {
            if changed.contains(&module.name)
                && item
                    .records
                    .iter()
                    .any(|r| matches!(r.payload(), SymbolFact::Binding(_)))
            {
                *item = read(item.index, &project);
            }
        }
    }
    found
}

/// Keep the facade's own evidence. Only the kind comes from the unique import target.
pub(in crate::survey) fn classify_reexports(
    found: &mut [super::Found<'_>],
    context: &super::Context<'_>,
) {
    let hidden = std::collections::HashSet::new();
    for record in found.iter_mut().flat_map(|item| &mut item.records) {
        let Some(data) = record.alias_mut() else {
            continue;
        };
        if context
            .resolve(&data.name, data.module.as_str(), &hidden)
            .is_some_and(|(_, sym)| sym.type_alias)
        {
            data.symbol_category = Some(SymbolCategory::TypeAlias);
        }
    }
}

/// Accept a builtin frozen set only when its input names closed local enum literals.
fn constant(value: &Expr, reading: &Reading<'_>, stated: &[Record<SymbolFact>]) -> bool {
    if let Expr::Call(call) = value {
        let [Expr::Set(items)] = &call.arguments.args[..] else {
            return false;
        };
        return plain_name(&call.func) == Some("frozenset")
            && reading.bound.unbound("frozenset")
            && call.arguments.keywords.is_empty()
            && items
                .elts
                .iter()
                .all(|item| enum_literal(item, reading, stated));
    }
    matches!(
        value,
        Expr::StringLiteral(_)
            | Expr::NumberLiteral(_)
            | Expr::BooleanLiteral(_)
            | Expr::NoneLiteral(_)
            | Expr::BytesLiteral(_)
            | Expr::EllipsisLiteral(_)
    )
}

fn enum_literal(item: &Expr, reading: &Reading<'_>, stated: &[Record<SymbolFact>]) -> bool {
    let Expr::Attribute(access) = item else {
        return false;
    };
    let Some(owner) = plain_name(&access.value) else {
        return false;
    };
    // Each intervening statement can change the class or pass it to another function.
    let before = reading
        .body
        .partition_point(|stmt| stmt.end() <= item.start());
    let Some(Stmt::ClassDef(node)) = reading.body.get(..before).and_then(|body| body.last()) else {
        return false;
    };
    let [base] = node.bases() else { return false };
    let plain = node.name.as_str() == owner
        && node.decorator_list.is_empty()
        && imported(base, reading).is_some_and(|(module, _)| module == "enum")
        && node.body.iter().all(|s| !matches!(s, Stmt::FunctionDef(_)));
    plain
        && reading.local.get(owner).is_some_and(|class| !class.foreign)
        && stated.iter().any(|record| {
            matches!(record.payload(),
                SymbolFact::Class(data) if data.name == owner && data.enum_members.as_ref()
                    .is_some_and(|names| names.iter().any(|name| name == access.attr.as_str()))
            )
        })
}

/// The names of an admitted assignment, its category and its alias text.
type Admitted<'s> = (Vec<&'s str>, Option<SymbolCategory>, Option<String>, bool);

/// The annotation is `TypeAlias` of `typing`, read through its one plain import.
fn type_alias(annotation: &Expr, reading: &Reading<'_>) -> bool {
    imported(annotation, reading).is_some_and(|(module, symbol)| {
        reading.project.external.contains(&module)
            && matches!(module.as_str(), "typing" | "typing_extensions")
            && symbol == "TypeAlias"
    })
}

fn alias_operand(expr: &Expr, reading: &Reading<'_>, stated: &[Record<SymbolFact>]) -> bool {
    if let Some(name) = plain_name(expr) {
        if reading.local.contains_key(name)
            || builtin_alias_type(name) && reading.binders.builtin_visible(name)
            || stated
                .iter()
                .any(|r| matches!(r.payload(), SymbolFact::TypeAlias(data) if data.name == name))
        {
            return true;
        }
        if reading
            .project
            .imported_types
            .contains(&(reading.module.to_owned(), name.to_owned()))
            && reading
                .body
                .iter()
                .take_while(|stmt| stmt.end() <= expr.start())
                .any(|stmt| {
                    matches!(stmt, Stmt::ImportFrom(_)) && reading.bound.sole(name, stmt.start())
                })
        {
            return true;
        }
    }
    if let Some((module, symbol)) = imported(expr, reading) {
        if reading.project.external.contains(&module) {
            return !matches!(module.as_str(), "typing" | "typing_extensions") || symbol != "Any";
        }
        return matches!(expr, Expr::Attribute(_))
            && reading.project.class(&module, &symbol).is_some();
    }
    // A package can export a submodule, as in `from lxml import etree`.
    matches!(expr, Expr::Attribute(attr) if imported(&attr.value, reading)
        .is_some_and(|(module, _)| reading.project.external.contains(&module)
            && !matches!(module.as_str(), "typing" | "typing_extensions")))
}

fn builtin_alias_type(name: &str) -> bool {
    builtin_roles::has(name, Role::ANNOTATION)
        || crate::survey::call_count::builtin_exception(name)
        || matches!(
            name,
            "BaseExceptionGroup"
                | "ExceptionGroup"
                | "classmethod"
                | "enumerate"
                | "filter"
                | "map"
                | "reversed"
                | "staticmethod"
                | "super"
                | "zip"
        )
}

fn alias_expression(expr: &Expr, reading: &Reading<'_>, stated: &[Record<SymbolFact>]) -> bool {
    let valid = |item: &Expr| alias_expression(item, reading, stated);
    match expr {
        Expr::Name(_) | Expr::Attribute(_) => alias_operand(expr, reading, stated),
        Expr::BinOp(op) => {
            let operand = |item: &Expr| match item {
                Expr::NoneLiteral(_) => true,
                Expr::List(_) | Expr::Tuple(_) => false,
                _ => valid(item),
            };
            op.op == Operator::BitOr && operand(&op.left) && operand(&op.right)
        }
        Expr::Subscript(sub) if valid(&sub.value) => {
            let Expr::Tuple(args) = &*sub.slice else {
                return valid(&sub.slice);
            };
            match args.elts.as_slice() {
                [item, Expr::EllipsisLiteral(_)] => {
                    valid(item)
                        && (plain_name(&sub.value) == Some("tuple")
                            && reading.bound.unbound("tuple")
                            || imported(&sub.value, reading).is_some_and(|(module, name)| {
                                matches!(module.as_str(), "typing" | "typing_extensions")
                                    && name == "Tuple"
                            }))
                }
                [Expr::EllipsisLiteral(_), result] => {
                    valid(result)
                        && imported(&sub.value, reading).is_some_and(|(module, name)| {
                            matches!(
                                module.as_str(),
                                "collections.abc" | "typing" | "typing_extensions"
                            ) && name == "Callable"
                        })
                }
                _ => args.elts.iter().all(valid),
            }
        }
        Expr::List(items) => items.elts.iter().all(valid),
        Expr::Tuple(items) => items.elts.iter().all(valid),
        _ => false,
    }
}

/// The records of one module-body assignment: one for each of its names that it binds alone.
pub(super) fn records(
    scan: &mut Reader<'_, '_>,
    statement: &Stmt,
    reading: &Reading<'_>,
    stated: &[Record<SymbolFact>],
) -> Vec<Record<SymbolFact>> {
    let start = statement.range().start();
    let Some((names, category, alias, binding)) = admitted(scan, statement, reading, stated) else {
        return Vec::new();
    };
    let sole = names
        .into_iter()
        .filter(|name| reading.bound.sole(name, start));
    sole.map(|name| record(scan, statement, name, (category, alias.clone(), binding)))
        .collect()
}

/// The names of an admitted assignment, with the category and the alias text.
fn admitted<'s>(
    scan: &Reader<'_, '_>,
    statement: &'s Stmt,
    reading: &Reading<'_>,
    stated: &[Record<SymbolFact>],
) -> Option<Admitted<'s>> {
    match statement {
        Stmt::Assign(node) => {
            let names: Vec<&str> = node.targets.iter().filter_map(plain_name).collect();
            let kind = !constant(&node.value, reading, stated);
            (names.len() == node.targets.len()).then_some((names, None, None, kind))
        }
        Stmt::AnnAssign(node) => {
            let name = plain_name(&node.target)?;
            let value = node.value.as_deref()?;
            if !type_alias(&node.annotation, reading) {
                return Some((vec![name], None, None, !constant(value, reading, stated)));
            }
            if !alias_expression(value, reading, stated) {
                return Some((vec![name], None, None, true));
            }
            let text = match value {
                Expr::Name(_) | Expr::Attribute(_) => scan.text(Some(value)),
                Expr::Subscript(_) | Expr::BinOp(_) => scan.written_text(Some(value)),
                _ => return Some((vec![name], None, None, true)),
            }
            .ok()
            .flatten()?;
            Some((
                vec![name],
                Some(SymbolCategory::TypeAlias),
                Some(text),
                false,
            ))
        }
        _ => None,
    }
}

/// The records that no other reader states for a module-body statement: a re-export, and a
/// decorated definition. A decorator may replace the object, but it cannot unbind the name, so
/// the name is a binding of the module (no kind is claimed).
pub(super) fn extra(
    scan: &mut Reader<'_, '_>,
    statement: &Stmt,
    bound: &Bound,
    exported: &std::collections::HashSet<String>,
    stated: &[Record<SymbolFact>],
) -> Vec<Record<SymbolFact>> {
    let name = match statement {
        Stmt::FunctionDef(node) if !node.decorator_list.is_empty() => node.name.as_str(),
        Stmt::ClassDef(node) if !node.decorator_list.is_empty() => node.name.as_str(),
        _ => return reexports(scan, statement, bound, exported),
    };
    let start = statement.range().start();
    if !bound.sole(name, start) || stated.iter().any(|record| record.title == name) {
        return Vec::new();
    }
    vec![record(scan, statement, name, (None, None, true))]
}

/// The records of a re-export (`from m import X as X`, PEP 484, or a name that a literal `__all__` lists): one alias for each name
/// that this statement binds alone.
fn reexports(
    scan: &mut Reader<'_, '_>,
    statement: &Stmt,
    bound: &Bound,
    exported: &std::collections::HashSet<String>,
) -> Vec<Record<SymbolFact>> {
    let Stmt::ImportFrom(node) = statement else {
        return Vec::new();
    };
    let start = statement.range().start();
    let kept = node.names.iter().filter(|alias| {
        let own = alias.asname.as_ref().unwrap_or(&alias.name).as_str();
        let explicit = alias.asname.is_some() && own == alias.name.as_str();
        (explicit || exported.contains(own)) && bound.sole(own, start)
    });
    kept.map(|alias| {
        record(
            scan,
            statement,
            alias.asname.as_ref().unwrap_or(&alias.name).as_str(),
            (None, None, false),
        )
    })
    .collect()
}

fn record(
    scan: &mut Reader<'_, '_>,
    statement: &Stmt,
    name: &str,
    (category, alias, binding): (Option<SymbolCategory>, Option<String>, bool),
) -> Record<SymbolFact> {
    let module = scan.module;
    let qualname = format!("{}.{name}", module.name);
    let mut data = ValueData::declared(header(module, (name, &module.name), None), category);
    data.alias = alias;
    let fact = match (category, binding, statement) {
        (Some(_), _, _) => SymbolFact::TypeAlias(data),
        (None, true, _) => SymbolFact::Binding(data),
        (None, false, Stmt::ImportFrom(_)) => SymbolFact::Alias(data),
        (None, false, Stmt::AnnAssign(node)) => {
            if let Ok(Some(annotation)) = scan.text(Some(&node.annotation)) {
                data.annotation = Nullable::Value(annotation);
            }
            SymbolFact::StaticConstant(data)
        }
        (None, false, _) => SymbolFact::StaticConstant(data),
    };
    let crate::module::Location { line, column, .. } = module.location(statement);
    let id = stable_id(
        "SYM",
        &[
            Part::Text(&qualname),
            Part::Text(&module.rel),
            Part::Number(line),
            Part::Number(column),
        ],
    );
    let evidence = scan.evidence(statement);
    let mut subjects = vec![qualname, module.name.clone()];
    subjects.sort();
    Record::fact(
        FactId::new(id),
        Area::RepositoryTopology,
        name.to_owned(),
        subjects,
        vec![EvidenceId::new(evidence)],
        fact,
    )
}
