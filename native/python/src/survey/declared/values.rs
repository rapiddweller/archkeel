// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The module values that one plain statement binds (AD-520, rule 8): a constant
//! (`NAME = 1`) and a type alias (`NAME: TypeAlias = other`). Release 4.0.1 admits these two as
//! `static_constant` and `type_alias`. Any other plain value is a binding of the module.

use archkeel_facts::data::ValueData;
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId};
use archkeel_facts::vocab::{Area, EvidenceClass, SymbolCategory};
use archkeel_facts::{Record, SymbolFact};
use ruff_python_ast::{Expr, Stmt};
use ruff_text_size::Ranged;

use super::found::AliasSource;
use super::kind::{imported, Reading};
use super::reader::{header, Reader};
use crate::survey::bound::Bound;

/// The value of an `ast.Constant`.
fn constant(value: &Expr) -> bool {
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

/// The names of an admitted assignment, its category and its alias text.
type Admitted<'s> = (Vec<&'s str>, Option<SymbolCategory>, Option<String>, bool);

fn plain_name(target: &Expr) -> Option<&str> {
    match target {
        Expr::Name(name) => Some(name.id.as_str()),
        _ => None,
    }
}

/// The annotation is `TypeAlias` of `typing`, read through its one plain import.
fn type_alias(annotation: &Expr, reading: &Reading<'_>) -> bool {
    imported(annotation, reading).is_some_and(|(module, symbol)| {
        matches!(module.as_str(), "typing" | "typing_extensions") && symbol == "TypeAlias"
    })
}

/// The records of one module-body assignment: one for each of its names that it binds alone.
pub(super) fn records(
    scan: &mut Reader<'_, '_>,
    statement: &Stmt,
    bound: &Bound,
    reading: &Reading<'_>,
) -> Vec<Record<SymbolFact>> {
    let start = statement.range().start();
    let Some((names, category, alias, binding)) = admitted(scan, statement, reading) else {
        return Vec::new();
    };
    let sole = names.into_iter().filter(|name| bound.sole(name, start));
    sole.map(|name| record(scan, statement, name, (category, alias.clone(), binding)))
        .collect()
}

/// The names of an assignment that 4.0.1 admits, with the category and the alias text.
fn admitted<'s>(
    scan: &Reader<'_, '_>,
    statement: &'s Stmt,
    reading: &Reading<'_>,
) -> Option<Admitted<'s>> {
    match statement {
        Stmt::Assign(node) => {
            let names: Vec<&str> = node.targets.iter().filter_map(plain_name).collect();
            let kind = !constant(&node.value);
            (names.len() == node.targets.len()).then_some((names, None, None, kind))
        }
        Stmt::AnnAssign(node) => {
            let name = plain_name(&node.target)?;
            let value = node.value.as_deref()?;
            if !type_alias(&node.annotation, reading) {
                if constant(value) {
                    return Some((vec![name], None, None, false));
                }
                return Some((vec![name], None, None, true));
            }
            let text = scan.text(Some(value)).ok().flatten()?;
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

/// A form that can only name a type: a subscript (`dict[str, object]`) or a union (`A | B`).
fn type_form(value: &Expr) -> bool {
    matches!(value, Expr::Subscript(_))
        || matches!(value, Expr::BinOp(node) if node.op == ruff_python_ast::Operator::BitOr)
}

/// The alias bodies of one module-body statement: `NAME: TypeAlias = ...`, `type NAME = ...`
/// without type parameters, and `NAME = <subscript or union>`. Only the one plain statement that
/// binds `NAME` counts: a name with another binder, or bound in a branch, has no alias.
pub(super) fn aliases<'m>(
    module: &str,
    statement: &'m Stmt,
    bound: &Bound,
    reading: &Reading<'_>,
) -> Option<AliasSource<'m>> {
    let (name, expr, plain) = match statement {
        Stmt::AnnAssign(node) if type_alias(&node.annotation, reading) => {
            (plain_name(&node.target)?, node.value.as_deref()?, false)
        }
        Stmt::TypeAlias(node) if node.type_params.is_none() => {
            (plain_name(&node.name)?, &*node.value, false)
        }
        Stmt::Assign(node) if type_form(&node.value) => {
            let [target] = node.targets.as_slice() else {
                return None;
            };
            (plain_name(target)?, &*node.value, true)
        }
        _ => return None,
    };
    bound
        .sole(name, statement.range().start())
        .then(|| AliasSource {
            qualname: format!("{module}.{name}"),
            expr,
            plain,
        })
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
        let mut made = record(
            scan,
            statement,
            alias.asname.as_ref().unwrap_or(&alias.name).as_str(),
            (None, None, false),
        );
        if let SymbolFact::StaticConstant(data) = made.data {
            made.data = SymbolFact::Alias(data);
        }
        made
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
    let fact = match (category, binding) {
        (Some(_), _) => SymbolFact::TypeAlias(data),
        (None, true) => SymbolFact::Binding(data),
        (None, false) => SymbolFact::StaticConstant(data),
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
    Record {
        id: FactId::new(id),
        evidence_class: EvidenceClass::Fact,
        area: Area::RepositoryTopology,
        title: name.to_owned(),
        subjects,
        evidence_ids: vec![EvidenceId::new(evidence)],
        fact_ids: Vec::new(),
        data: fact,
    }
}
