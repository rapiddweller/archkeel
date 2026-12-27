// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The module values that one plain statement binds (AD-520, rule 8): a constant
//! (`NAME = 1`) and a type alias (`NAME: TypeAlias = other`). Release 4.0.1 admits these two as
//! `static_constant` and `type_alias`. AD-3523 adds closed frozen sets of enum literals.

use std::collections::{HashMap, HashSet};

use archkeel_facts::data::{AliasOperand, ValueData};
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId};
use archkeel_facts::nullable::{Literal, Nullable};
use archkeel_facts::vocab::{AliasGap, Area, Status, SymbolCategory};
use archkeel_facts::{FactData, Record, SymbolFact};
use ruff_python_ast::{Expr, Operator, Stmt};
use ruff_text_size::Ranged;

use super::found::{Alias, Found};
use super::kind::{imported, Reading, ROUNDS};
use super::reader::{header, Reader};
use super::sites::{qualified_name, Context, TypeRef};
use crate::module::Module;
use crate::survey::bound::Bound;

/// Record each occurrence after indexing. A facade keeps its own site and the origin's gap.
pub(in crate::survey) fn classify_aliases(
    found: &mut [Found<'_>],
    context: &Context<'_>,
    modules: &[Module],
    bounds: &[Bound],
) {
    let mut operands = HashMap::new();
    for item in &*found {
        let module = &modules[item.index];
        for alias in &item.aliases {
            let mut reader = AliasReader {
                context,
                module,
                bound: &bounds[item.index],
                rows: Vec::new(),
            };
            if alias.value.is_ellipsis_literal_expr() {
                reader.record(alias.value, Err(AliasGap::Opaque));
            } else {
                reader.expression(alias.value, false);
            }
            operands.insert(format!("{}.{}", module.name, alias.name), reader.rows);
        }
    }
    let gaps = alias_gaps(&mut operands);
    let hidden = HashSet::new();
    for record in found.iter_mut().flat_map(|item| &mut item.records) {
        let Some(data) = record.alias_mut() else {
            continue;
        };
        let target = if data.symbol_category == Some(SymbolCategory::TypeAlias) {
            let key = format!("{}.{}", data.module.as_str(), data.name);
            data.alias_operands = operands.remove(&key);
            key
        } else {
            let Some((target, _)) = context.resolve(&data.name, data.module.as_str(), &hidden)
            else {
                continue;
            };
            target
        };
        if let Some(gap) = gaps.get(&target) {
            data.symbol_category = Some(SymbolCategory::TypeAlias);
            data.alias_gap = *gap;
        }
    }
}

/// Only an earlier round can supply an alias. Keep the known binding even if its origin has a gap.
fn alias_gaps(
    operands: &mut HashMap<String, Vec<AliasOperand>>,
) -> HashMap<String, Option<AliasGap>> {
    let mut gaps = HashMap::new();
    for _ in 0..ROUNDS {
        let mut ready = Vec::new();
        for (name, rows) in operands.iter() {
            if gaps.contains_key(name) {
                continue;
            }
            // Wait for earlier dependencies before selecting the first failure.
            let mut pending = false;
            let gap = rows.iter().find_map(|row| {
                let target = row.binding.as_ref().filter(|t| operands.contains_key(*t));
                pending |= target.is_some_and(|key| !gaps.contains_key(key));
                row.gap
                    .or(target.and_then(|key| gaps.get(key).copied().flatten()))
            });
            if !pending {
                ready.push((name.clone(), gap));
            }
        }
        if ready.is_empty() {
            break;
        }
        gaps.extend(ready);
    }
    for (name, rows) in operands.iter() {
        gaps.entry(name.clone()).or_insert_with(|| {
            let recursive = rows.iter().any(|row| row.binding.as_ref() == Some(name));
            Some(if recursive {
                AliasGap::Late
            } else {
                AliasGap::Opaque
            })
        });
    }
    for row in operands.values_mut().flatten() {
        if let Some(Some(gap)) = row.binding.as_ref().and_then(|key| gaps.get(key)) {
            row.gap = Some(*gap);
            row.status = Status::Unresolved;
        }
    }
    gaps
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

struct AliasReader<'a> {
    context: &'a Context<'a>,
    module: &'a Module,
    bound: &'a Bound,
    rows: Vec<AliasOperand>,
}

impl AliasReader<'_> {
    /// An operand needs a written binding that is available where the assignment runs.
    fn named(&self, expr: &Expr) -> Result<String, AliasGap> {
        let name = qualified_name(expr).ok_or(AliasGap::Opaque)?;
        if self.bound.unbound(&name) && crate::survey::call_count::builtin(&name) {
            return Ok(format!("builtins.{name}"));
        }
        let first = crate::module::first_part(&name);
        // An explicit TypeAlias assignment evaluates its right side immediately.
        if !self.bound.bound_before(first, expr.start()) {
            return Err(if self.bound.unbound(first) {
                AliasGap::MissingName
            } else if self.bound.kind(first).is_some() {
                AliasGap::Late
            } else {
                AliasGap::Opaque
            });
        }
        match self
            .context
            .named_type(&name, &self.module.name, &HashSet::new(), true)?
        {
            TypeRef::Named(name) | TypeRef::External(name) => Ok(name),
            TypeRef::Builtin(name) => Ok(format!("builtins.{name}")),
            _ => Err(AliasGap::Opaque),
        }
    }

    fn record(&mut self, expr: &Expr, result: Result<String, AliasGap>) {
        let location = self.module.location(expr);
        let (binding, gap, status) = match result {
            Ok(binding) => (Some(binding), None, Status::Resolved),
            Err(gap) => (None, Some(gap), Status::Unresolved),
        };
        self.rows.push(AliasOperand {
            written: self.module.text()[Module::span(expr)].to_owned(),
            binding,
            gap,
            status,
            line: location.line,
            column: location.column,
        });
    }

    fn expression(&mut self, expr: &Expr, literal: bool) {
        match expr {
            Expr::Name(_) | Expr::Attribute(_) => self.record(expr, self.named(expr)),
            Expr::StringLiteral(_) if !literal => self.record(expr, Err(AliasGap::Opaque)),
            _ if expr.is_literal_expr() => {}
            Expr::BinOp(op) if op.op == Operator::BitOr => {
                self.expression(&op.left, literal);
                self.expression(&op.right, literal);
            }
            Expr::Subscript(sub) => self.application(&sub.value, &sub.slice),
            Expr::List(items) => items
                .elts
                .iter()
                .for_each(|item| self.expression(item, literal)),
            Expr::Tuple(items) => items
                .elts
                .iter()
                .for_each(|item| self.expression(item, literal)),
            Expr::Starred(item) => self.expression(&item.value, literal),
            _ => self.record(expr, Err(AliasGap::Opaque)),
        }
    }

    fn application(&mut self, head: &Expr, slice: &Expr) {
        let binding = if matches!(head, Expr::Name(_) | Expr::Attribute(_)) {
            let result = self.named(head);
            let binding = result.as_ref().ok().cloned();
            self.record(head, result);
            binding
        } else {
            self.expression(head, false);
            None
        };
        // Strings in Literal and Annotated metadata are values. Names still need bindings.
        match (binding.as_deref(), slice) {
            (Some("typing.Literal" | "typing_extensions.Literal"), _) => {
                self.expression(slice, true)
            }
            (Some("typing.Annotated" | "typing_extensions.Annotated"), Expr::Tuple(items)) => {
                for (index, item) in items.elts.iter().enumerate() {
                    self.expression(item, index != 0);
                }
            }
            _ => self.expression(slice, false),
        }
    }
}

/// The records of one module-body assignment: one for each of its names that it binds alone.
pub(super) fn records<'m>(
    scan: &mut Reader<'_, '_>,
    shaper: &super::shapes::Shaper<'_>,
    statement: &'m Stmt,
    reading: &Reading<'_>,
    stated: &[Record<SymbolFact>],
    aliases: &mut Vec<Alias<'m>>,
) -> Vec<Record<SymbolFact>> {
    let start = statement.range().start();
    let Some((names, category, alias, binding)) =
        admitted(scan, statement, reading, stated, aliases)
    else {
        return Vec::new();
    };
    let sole = names
        .into_iter()
        .filter(|name| reading.bound.sole(name, start));
    sole.map(|name| {
        record(
            scan,
            statement,
            name,
            (category, alias.clone(), binding),
            Some(shaper),
        )
    })
    .collect()
}

/// The names of an admitted assignment, with the category and the alias text.
fn admitted<'s>(
    scan: &Reader<'_, '_>,
    statement: &'s Stmt,
    reading: &Reading<'_>,
    stated: &[Record<SymbolFact>],
    aliases: &mut Vec<Alias<'s>>,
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
            // Keep every written declaration. An unreadable form gets the cause `opaque operand`.
            if reading.bound.sole(name, statement.start()) {
                aliases.push(Alias { name, value });
            }
            let text = scan.module.text()[Module::span(value)].to_owned();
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
    vec![record(scan, statement, name, (None, None, true), None)]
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
            None,
        )
    })
    .collect()
}

fn literal(value: &Expr) -> Option<(Literal, &'static str)> {
    use ruff_python_ast::Number;
    match value {
        Expr::StringLiteral(text) => Some((Literal::Text(text.value.to_str().to_owned()), "str")),
        Expr::BooleanLiteral(item) => Some((Literal::Bool(item.value), "bool")),
        Expr::NumberLiteral(item) => match &item.value {
            Number::Int(n) => Some((Literal::Integer(n.as_i64()?), "int")),
            Number::Float(n) if n.is_finite() => Some((Literal::Float(*n), "float")),
            _ => None,
        },
        _ => None,
    }
}

fn record(
    scan: &mut Reader<'_, '_>,
    statement: &Stmt,
    name: &str,
    (category, alias, binding): (Option<SymbolCategory>, Option<String>, bool),
    shaper: Option<&super::shapes::Shaper<'_>>,
) -> Record<SymbolFact> {
    let module = scan.module;
    let qualname = format!("{}.{name}", module.name);
    let mut data = ValueData::declared(header(module, (name, &module.name), None), category, None);
    data.alias = alias;
    let fact = match (category, binding, statement) {
        (Some(_), _, _) => SymbolFact::TypeAlias(data),
        (None, true, _) => SymbolFact::Binding(data),
        (None, false, Stmt::ImportFrom(_)) => SymbolFact::Alias(data),
        (None, false, Stmt::AnnAssign(node)) => {
            if let Ok(Some(annotation)) = scan.text(Some(&node.annotation)) {
                data.annotation = Nullable::Value(annotation);
                data.annotation_shape =
                    shaper.map(|reader| reader.shape(&node.annotation, &Default::default(), 0));
            }
            SymbolFact::StaticConstant(data)
        }
        (None, false, _) => {
            if let Stmt::Assign(node) = statement {
                if let Some((value, ty)) = literal(&node.value) {
                    data.constant = Nullable::Value(value);
                    data.literal_type = Some(ty.to_owned());
                    data.annotation_shape = Some(super::shapes::builtin(ty, ty.to_owned()));
                }
            }
            SymbolFact::StaticConstant(data)
        }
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
    value_record(
        FactId::new(id),
        vec![EvidenceId::new(evidence)],
        name,
        &module.name,
        fact,
    )
}

fn value_record(
    id: FactId,
    evidence: Vec<EvidenceId>,
    name: &str,
    module: &str,
    fact: SymbolFact,
) -> Record<SymbolFact> {
    let mut subjects = vec![module.to_owned()];
    subjects.extend(fact.fields().qualified_name.map(str::to_owned));
    subjects.sort();
    Record::fact(
        id,
        Area::RepositoryTopology,
        name.to_owned(),
        subjects,
        evidence,
        fact,
    )
}
