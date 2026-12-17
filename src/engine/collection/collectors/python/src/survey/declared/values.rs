// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The module values that one plain statement binds (AD-520, rule 8): a constant
//! (`NAME = 1`) and a type alias (`NAME: TypeAlias = other`). Release 4.0.1 admits these two as
//! `static_constant` and `type_alias`. AD-3523 adds closed frozen sets of enum literals.

use std::collections::{HashMap, HashSet};

use archkeel_facts::data::ValueData;
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId};
use archkeel_facts::nullable::{Literal, Nullable};
use archkeel_facts::vocab::{Area, SymbolCategory};
use archkeel_facts::{FactData, Record, SymbolFact};
use ruff_python_ast::{Expr, Operator, Stmt};
use ruff_text_size::Ranged;

use super::found::{Alias, AliasOperand};
use super::kind::{imported, Reading, ROUNDS};
use super::operands::{self, Form, Need, Value};
use super::reader::{header, Reader};
use super::sites::{qualified_name, TypeRef};
use super::standard::Proof;
use crate::module::builtin_roles::{self, Role};
use crate::module::Module;
use crate::survey::bound::Bound;

/// A facade keeps its own evidence and takes only the proven kind of its target.
pub(in crate::survey) fn classify_aliases(
    found: &mut [super::Found<'_>],
    context: &super::Context<'_>,
    proof: &Proof,
    modules: &[Module],
    bounds: &[Bound],
) {
    let mut pending = HashMap::new();
    for item in &*found {
        let module = &modules[item.index].name;
        for alias in &item.aliases {
            let mut reader = AliasReader {
                context,
                proof,
                module,
                bound: &bounds[item.index],
                deps: Vec::new(),
            };
            if reader.expression(alias.value, Need::Leaf) {
                pending.insert(format!("{module}.{}", alias.name), reader.deps);
            }
        }
    }
    // Only a prior round can supply an alias operand. A cycle cannot prove itself.
    let mut proven = HashSet::new();
    for _ in 0..ROUNDS {
        let ready: Vec<_> = pending
            .iter()
            .filter(|(_, deps)| {
                deps.iter().all(|(dep, role)| {
                    proven.contains(dep)
                        && (*role == Need::Leaf
                            || proof.value(dep).is_some_and(|kind| kind.supports(*role)))
                })
            })
            .map(|(name, _)| name.clone())
            .collect();
        if ready.is_empty() {
            break;
        }
        for name in ready {
            pending.remove(&name);
            proven.insert(name);
        }
    }
    let hidden = HashSet::new();
    for record in found.iter_mut().flat_map(|item| &mut item.records) {
        if let SymbolFact::TypeAlias(data) = record.payload() {
            let target = record.payload().fields().qualified_name;
            if !target.is_some_and(|name| proven.contains(name)) {
                let mut binding = data.clone();
                binding.symbol_category = None;
                *record = value_record(
                    record.fact_id().clone(),
                    record.evidence_ids.clone(),
                    &data.name,
                    data.module.as_str(),
                    SymbolFact::Binding(binding),
                );
            }
            continue;
        }
        let Some(data) = record.alias_mut() else {
            continue;
        };
        if context
            .resolve(&data.name, data.module.as_str(), &hidden)
            .is_some_and(|(target, _)| proven.contains(&target))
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
    context: &'a super::Context<'a>,
    proof: &'a Proof,
    module: &'a str,
    bound: &'a Bound,
    deps: Vec<(String, Need)>,
}

impl AliasReader<'_> {
    fn named(&mut self, expr: &Expr, role: Need) -> Option<TypeRef> {
        let name = qualified_name(expr)?;
        if self.bound.unbound(&name) {
            if let Some(builtin) = builtin_roles::named(Role::ANNOTATION).find(|&n| n == name) {
                return Value::builtin(builtin)
                    .supports(role)
                    .then_some(TypeRef::Builtin(builtin));
            }
            if role == Need::Leaf && crate::survey::call_count::builtin_exception(&name) {
                return Some(TypeRef::Named(name));
            }
        }
        // An explicit TypeAlias assignment evaluates its right side immediately.
        if !self
            .bound
            .bound_before(crate::module::first_part(&name), expr.start())
        {
            return None;
        }
        let operand = AliasOperand {
            proof: self.proof,
            role,
            deps: &mut self.deps,
        };
        self.context
            .named_type(&name, self.module, &HashSet::new(), Some(operand))
    }

    fn expression(&mut self, expr: &Expr, role: Need) -> bool {
        match expr {
            Expr::Name(_) | Expr::Attribute(_) => match self.named(expr, role) {
                Some(TypeRef::External(_)) => role == Need::Leaf,
                Some(_) => true,
                None => false,
            },
            Expr::BinOp(op) if role == Need::Leaf && op.op == Operator::BitOr => {
                [&*op.left, &*op.right]
                    .into_iter()
                    .all(|item| item.is_none_literal_expr() || self.expression(item, Need::Leaf))
            }
            Expr::Subscript(sub) if role == Need::Leaf => self.application(&sub.value, &sub.slice),
            _ => false,
        }
    }

    fn application(&mut self, head: &Expr, slice: &Expr) -> bool {
        let role = Need::head(slice);
        let Some(target) = self.named(head, role) else {
            return false;
        };
        let tuple = match &target {
            TypeRef::Builtin("tuple") => true,
            TypeRef::External(name) => {
                matches!(name.as_str(), "typing.Tuple" | "typing_extensions.Tuple")
            }
            _ => false,
        };
        if tuple {
            if let Some([item, Expr::EllipsisLiteral(_)]) =
                slice.as_tuple_expr().map(|t| t.elts.as_slice())
            {
                return self.expression(item, Need::Leaf);
            }
        }
        let form = match target {
            TypeRef::External(name) => match self.proof.forms.get(&name) {
                Some(
                    form @ (Form::Callable | Form::Union | Form::TypeArgument | Form::Generic),
                ) => *form,
                _ if operands::collections()
                    .any(|(path, kind)| path == name && kind.supports(role)) =>
                {
                    Form::Generic
                }
                _ => return false,
            },
            _ => Form::Generic,
        };
        form.arguments(slice, |arg, role| self.expression(arg, role))
    }
}

/// The records of one module-body assignment: one for each of its names that it binds alone.
pub(super) fn records<'m>(
    scan: &mut Reader<'_, '_>,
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
    sole.map(|name| record(scan, statement, name, (category, alias.clone(), binding)))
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
            let written = match value {
                Expr::Name(_) | Expr::Attribute(_) => scan.text(Some(value)),
                Expr::Subscript(_) | Expr::BinOp(_) => scan.written_text(Some(value)),
                _ => return Some((vec![name], None, None, true)),
            };
            let Ok(Some(text)) = written else {
                return Some((vec![name], None, None, true));
            };
            if reading.bound.sole(name, statement.start()) {
                aliases.push(Alias { name, value });
            }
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
            }
            SymbolFact::StaticConstant(data)
        }
        (None, false, _) => {
            if let Stmt::Assign(node) = statement {
                if let Some((value, ty)) = literal(&node.value) {
                    data.constant = Nullable::Value(value);
                    data.literal_type = Some(ty.to_owned());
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
