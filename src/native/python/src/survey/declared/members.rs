// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The members of a class that its body binds once (AD-518, rules 3, 5 and 7): the attributes
//! with the enum literals, and the decorator of a method.
//!
//! The reader looks at the direct statements of the body only. Whatever another statement binds
//! (`if`, `for`, `del`, a walrus, `global`) makes `Bound::sole` false for that name, so a name is
//! never written when anything else can bind it.

use crate::survey::annotation_forms::inert_annotation;
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId};
use archkeel_facts::nested::AttributeDeclaration;
use archkeel_facts::vocab::MethodKind;
use std::collections::HashSet;

use ruff_python_ast::{Expr, Number, Stmt, StmtClassDef, StmtFunctionDef, UnaryOp};
use ruff_text_size::Ranged;

use super::kind::Kind;
use super::reader::{Reader, Unwritable};
use crate::declare::visibility;
use crate::module::builtin_roles::{self, Role};
use crate::survey::binders::Binders;
use crate::survey::bound::Bound;
use crate::survey::class_writes::ClassWrites;
use crate::survey::value::{assignment_parts, inert_header};

/// The attributes of a class and, for an enum, the names of its literals.
pub(super) struct Attributes<'m> {
    pub annotations: Vec<(&'m str, &'m Expr)>,
    pub declarations: Vec<AttributeDeclaration>,
    pub literals: Option<Vec<String>>,
}

/// The declared attributes of a class body. An enum lists a name only when the whole body is
/// proven: constants for literals, methods, a docstring and `pass`; else it lists none.
pub(super) fn attributes<'m>(
    scan: &mut Reader<'_, '_>,
    node: &'m StmtClassDef,
    bound: &Bound,
    kind: Kind,
    postponed: bool,
) -> Result<Attributes<'m>, Unwritable> {
    let mut annotations = Vec::new();
    let enumeration = kind == Kind::Enum;
    let mut found = Vec::new();
    let mut keys = HashSet::new();
    for statement in &node.body {
        let start = statement.range().start();
        annotations.extend(field_annotation(statement, bound));
        let (names, annotation) = match statement {
            // A getter declares the attribute, not a method or the type of its result.
            Stmt::FunctionDef(getter) if !enumeration && property(scan, node, bound, getter) => {
                (vec![getter.name.as_str()], None)
            }
            // A bare annotation declares an instance attribute without binding a value (AD-748).
            Stmt::AnnAssign(assign) => match (&*assign.target, assign.value.as_deref()) {
                (_, _) if enumeration => return Ok(open()),
                (Expr::Name(name), Some(value)) if constant(value) => {
                    let annotation = scan.text(Some(&assign.annotation)).unwrap_or(None);
                    (vec![name.id.as_str()], annotation)
                }
                (Expr::Name(name), None)
                    if matches!(&*assign.annotation, Expr::Name(annotation)
                        if builtin_roles::named(Role::ANNOTATION).any(|builtin| builtin == annotation.id.as_str())
                        && bound.unbound(annotation.id.as_str())
                        && !namespace_holds(scan, &node.body, annotation.id.as_str())) =>
                {
                    let annotation = scan.text(Some(&assign.annotation)).unwrap_or(None);
                    (vec![name.id.as_str()], annotation)
                }
                _ => continue,
            },
            Stmt::Assign(assign) => {
                let names: Vec<&str> = assign.targets.iter().filter_map(plain_name).collect();
                let plain = names.len() == assign.targets.len();
                if enumeration && !(plain && enum_literal(assign, &names)) {
                    return Ok(open());
                }
                if !plain || (!enumeration && !constant(&assign.value)) {
                    continue;
                }
                let key = value_key(&assign.value);
                if enumeration && !key.is_some_and(|key| keys.insert(key)) {
                    return Ok(open());
                }
                (names, None)
            }
            other => {
                if enumeration && !inert(other, postponed) {
                    return Ok(open());
                }
                continue;
            }
        };
        for name in names {
            if mangled(name) && enumeration {
                return Ok(open());
            }
            if mangled(name) {
                continue;
            }
            if bound.sole(name, start) {
                found.push(declaration(scan, statement, name, annotation.clone()));
            } else if enumeration {
                return Ok(open());
            }
        }
    }
    let literals = enumeration.then(|| found.iter().map(|item| item.name.clone()).collect());
    Ok(Attributes {
        annotations,
        declarations: found,
        literals,
    })
}

fn field_annotation<'a>(stmt: &'a Stmt, bound: &Bound) -> Option<(&'a str, &'a Expr)> {
    let Stmt::AnnAssign(field) = stmt else {
        return None;
    };
    let key = plain_name(&field.target)?;
    (!mangled(key) && bound.sole(key, stmt.start())).then_some((key, &field.annotation))
}

fn property(
    scan: &Reader<'_, '_>,
    class: &StmtClassDef,
    bound: &Bound,
    getter: &StmtFunctionDef,
) -> bool {
    let [decorator] = getter.decorator_list.as_slice() else {
        return false;
    };
    matches!(&decorator.expression, Expr::Name(name) if name.id == "property")
        && class.decorator_list.is_empty()
        && class.type_params.is_none()
        && bound.unbound("property")
        && !scan.shadowed.contains(&"property")
}

/// An enum whose body is not proven lists no member: a literal that the scan does not name is
/// absent, never an attribute.
pub(super) fn open<'m>() -> Attributes<'m> {
    Attributes {
        annotations: Vec::new(),
        declarations: Vec::new(),
        literals: None,
    }
}

/// `__x` is `_A__x` at run time: the name is no member of the class under its written name.
pub(super) fn mangled(name: &str) -> bool {
    name.starts_with("__") && !name.ends_with("__")
}

/// The value of an enum literal, so that `R = 1; S = 1` is seen as an alias. Only a string and an
/// integer have a key: `1`, `1.0` and `True` are one value, so a float, a bool, bytes, `None` and
/// a tuple leave the enum open.
fn value_key(value: &Expr) -> Option<String> {
    match value {
        Expr::StringLiteral(node) => Some(format!("s:{}", node.value.to_str())),
        Expr::NumberLiteral(node) => int_key(&node.value, ""),
        Expr::UnaryOp(node) => match (&node.op, &*node.operand) {
            (UnaryOp::USub, Expr::NumberLiteral(inner)) => int_key(&inner.value, "-"),
            _ => None,
        },
        _ => None,
    }
}

fn int_key(number: &Number, sign: &str) -> Option<String> {
    match number {
        Number::Int(value) if value.to_string() == "0" => Some("i:0".to_owned()),
        Number::Int(value) => Some(format!("i:{sign}{value}")),
        _ => None,
    }
}

fn plain_name(target: &Expr) -> Option<&str> {
    match target {
        Expr::Name(name) => Some(name.id.as_str()),
        _ => None,
    }
}

/// Only evaluated expressions can bind extra names in the class namespace.
fn inert(statement: &Stmt, postponed: bool) -> bool {
    match statement {
        Stmt::Pass(_) => true,
        Stmt::Expr(node) => matches!(&*node.value, Expr::StringLiteral(_)),
        Stmt::FunctionDef(node) => {
            inert_header(node, postponed, |default| default.is_none_or(constant))
        }
        Stmt::AnnAssign(node) => {
            matches!(&*node.target, Expr::Name(_))
                && (postponed || inert_annotation(Some(&node.annotation)))
                && node.value.as_deref().is_none_or(constant)
        }
        Stmt::Assign(node) => {
            node.targets
                .iter()
                .all(|target| plain_name(target).is_some())
                && constant(&node.value)
        }
        _ => false,
    }
}

/// `NAME = constant`: a member (not a descriptor, not a private or special name).
fn enum_literal(assign: &ruff_python_ast::StmtAssign, names: &[&str]) -> bool {
    names.len() == 1 && !names[0].starts_with('_') && names[0] != "mro" && constant(&assign.value)
}

fn constant(value: &Expr) -> bool {
    match value {
        Expr::StringLiteral(_)
        | Expr::NumberLiteral(_)
        | Expr::BooleanLiteral(_)
        | Expr::NoneLiteral(_)
        | Expr::BytesLiteral(_) => true,
        Expr::UnaryOp(node) => {
            matches!(node.op, UnaryOp::USub | UnaryOp::UAdd)
                && matches!(&*node.operand, Expr::NumberLiteral(_))
        }
        Expr::Tuple(node) => node.elts.iter().all(constant),
        _ => false,
    }
}

/// `_class_attribute_declarations` for one name of one statement.
fn declaration(
    scan: &mut Reader<'_, '_>,
    statement: &Stmt,
    name: &str,
    annotation: Option<String>,
) -> AttributeDeclaration {
    let crate::module::Location {
        line,
        end_line,
        column,
    } = scan.module.location(statement);
    let id = stable_id(
        "ATTR",
        &[
            Part::Text(&scan.module.rel),
            Part::Number(line),
            Part::Number(end_line),
            Part::Number(column),
            Part::Text(name),
        ],
    );
    let getter = match statement {
        Stmt::FunctionDef(node) => node.decorator_list.first(),
        _ => None,
    };
    AttributeDeclaration {
        annotation,
        constant: archkeel_facts::nullable::Nullable::Absent,
        decorator_evidence_ids: getter.map(|d| vec![EvidenceId::new(scan.evidence(d))]),
        decorators: getter.map(|_| vec!["property".to_owned()]),
        definition_id: FactId::new(id),
        evidence_ids: vec![EvidenceId::new(scan.evidence(statement))],
        inferred_builtin_type: None,
        literal_value: None,
        name: name.to_owned(),
        is_static: match statement {
            Stmt::Assign(_) => Some(true),
            Stmt::FunctionDef(_) => Some(false),
            _ => None,
        },
        visibility: visibility(name),
    }
}

/// The method kind that the decorators of a method give, or `None` when a decorator may replace
/// the function (rule 5). `staticmethod` and `classmethod` count only as the builtins.
pub(super) fn method_kind(node: &StmtFunctionDef, binders: &Binders) -> Option<MethodKind> {
    let [decorator] = node.decorator_list.as_slice() else {
        // `__new__` is a static method, and the two hooks are class methods, without a decorator.
        return node
            .decorator_list
            .is_empty()
            .then(|| match node.name.as_str() {
                "__new__" => MethodKind::Static,
                "__init_subclass__" | "__class_getitem__" => MethodKind::Class,
                _ => MethodKind::Instance,
            });
    };
    match &decorator.expression {
        Expr::Name(name) if binders.builtin_visible(name.id.as_str()) => match name.id.as_str() {
            "staticmethod" => Some(MethodKind::Static),
            "classmethod" => Some(MethodKind::Class),
            _ => None,
        },
        _ => None,
    }
}

/// True when the namespace of the class can hold `name` when its annotation is read (#1714): a
/// `__slots__` entry (a member of the class), or, when the annotation is read late, a store of
/// the name in a file of the scan or a non-test file of the repository (AD-802).
fn namespace_holds(scan: &Reader<'_, '_>, body: &[Stmt], name: &str) -> bool {
    let slot = slots(body).is_none_or(|names| names.contains(name));
    slot || scan
        .writes
        .is_some_and(|writes| ClassWrites::can_write(writes, name))
}

/// The `__slots__` entries of a class body (#1523): each string of a literal string, tuple, list,
/// set or dict key. `None` when the body binds `__slots__` in any other form: a slot gets a member
/// in the class namespace, so a computed list can hold any name.
pub(super) fn slots(body: &[Stmt]) -> Option<HashSet<String>> {
    let mut found = HashSet::new();
    for stmt in body {
        let parts = match stmt {
            Stmt::AugAssign(node) => Some((vec![&*node.target], None)),
            _ => assignment_parts(stmt),
        };
        let Some((targets, value)) = parts else {
            continue;
        };
        let named =
            |target: &&Expr| matches!(target, Expr::Name(name) if name.id.as_str() == "__slots__");
        if !targets.iter().any(named) {
            continue;
        }
        found.extend(slot_names(value?)?);
    }
    Some(found)
}

fn slot_names(value: &Expr) -> Option<Vec<String>> {
    let items: Vec<&Expr> = match value {
        Expr::StringLiteral(_) => vec![value],
        Expr::Tuple(node) => node.elts.iter().collect(),
        Expr::List(node) => node.elts.iter().collect(),
        Expr::Set(node) => node.elts.iter().collect(),
        Expr::Dict(node) => node
            .items
            .iter()
            .map(|item| item.key.as_ref())
            .collect::<Option<_>>()?,
        _ => return None,
    };
    items
        .into_iter()
        .map(|item| match item {
            Expr::StringLiteral(text) => Some(text.value.to_str().to_owned()),
            _ => None,
        })
        .collect()
}

/// Only a closed body with every declaration accounted for can prove absence.
pub(super) fn closed(
    node: &StmtClassDef,
    attributes: &Attributes<'_>,
    methods: usize,
    postponed: bool,
) -> bool {
    if !slots(&node.body).is_some_and(|names| names.is_empty())
        || !node.keywords().is_empty()
        || !node.decorator_list.is_empty()
        || node.type_params.is_some()
        || !(node.bases().is_empty() || (node.bases().len() == 1 && attributes.literals.is_some()))
    {
        return false;
    }
    let mut fields = 0;
    let mut functions = 0;
    for stmt in &node.body {
        if !inert(stmt, postponed) {
            return false;
        }
        match stmt {
            Stmt::AnnAssign(_) => fields += 1,
            Stmt::Assign(_) if attributes.literals.is_some() => fields += 1,
            Stmt::Assign(_) => return false,
            Stmt::FunctionDef(_) => functions += 1,
            _ => {}
        }
    }
    fields == attributes.declarations.len() && functions == methods
}

const PARTIAL: &str =
    "a base, a metaclass, a decorator or a write after the class body can add a member";

/// The measured inventory of one kind of class member.
pub(super) fn inventory(
    kind: archkeel_facts::vocab::MemberKind,
    definition_ids: Vec<FactId>,
    closed: bool,
) -> archkeel_facts::nested::MemberInventory {
    use archkeel_facts::vocab::InventoryStatus;
    archkeel_facts::nested::MemberInventory {
        definition_ids,
        kind,
        reason: (!closed).then(|| PARTIAL.to_owned()),
        schema_version: "1.0.0".to_owned(),
        status: if closed {
            InventoryStatus::Complete
        } else {
            InventoryStatus::Partial
        },
    }
}
