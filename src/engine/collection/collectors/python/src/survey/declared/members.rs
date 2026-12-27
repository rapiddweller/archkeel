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
use archkeel_facts::type_shape::TypeShape;
use archkeel_facts::vocab::MethodKind;
use std::collections::HashSet;

use ruff_python_ast::{Expr, Stmt, StmtClassDef, StmtFunctionDef};
use ruff_text_size::Ranged;

use super::kind::Kind;
use super::literals::{constant, enum_member, value_key};
use super::reader::{Reader, Unwritable};
use crate::declare::visibility;
use crate::module::builtin_roles::{self, Role};
use crate::survey::binders::Binders;
use crate::survey::bound::Bound;
use crate::survey::class_writes::ClassWrites;
use crate::survey::value::{assignment_parts, inert_header};

/// The forms of `typing` and `dataclasses` that annotate a name without an instance field.
const NO_FIELD: [&str; 3] = ["ClassVar", "InitVar", "KW_ONLY"];

/// The attributes of a class and, for an enum, the names of its literals.
pub(super) struct Attributes {
    pub declarations: Vec<AttributeDeclaration>,
    pub literals: Option<Vec<String>>,
    /// The type of an annotated field is not resolved.
    pub unresolved: bool,
}

/// The declared attributes of a class body. An enum lists a name only when the whole body is
/// proven: constants for literals, methods, a docstring and `pass`; else it lists none.
pub(super) fn attributes(
    scan: &mut Reader<'_, '_>,
    shaper: &super::shapes::Shaper<'_>,
    node: &StmtClassDef,
    bound: &Bound,
    kind: Kind,
    postponed: bool,
) -> Result<Attributes, Unwritable> {
    let enumeration = kind == Kind::Enum;
    let slots = slots(&node.body);
    let hidden = shaper.class_scope(bound, slots.as_ref());
    let mut found = Vec::new();
    let mut keys = HashSet::new();
    for statement in &node.body {
        let start = statement.range().start();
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
            Stmt::Assign(_) if enumeration => {
                let Some((name, value)) = enum_member(statement) else {
                    return Ok(open());
                };
                if !value_key(value).is_some_and(|key| keys.insert(key)) {
                    return Ok(open());
                }
                (vec![name], None)
            }
            Stmt::Assign(assign) => {
                let names: Vec<&str> = assign.targets.iter().filter_map(plain_name).collect();
                if names.len() != assign.targets.len() || !constant(&assign.value) {
                    continue;
                }
                (names, None)
            }
            other => {
                if enumeration
                    && (matches!(other, Stmt::FunctionDef(f) if f.name.starts_with('_'))
                        || !inert(other, postponed))
                {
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
                let shape = field_shape(statement, enumeration, shaper, &hidden);
                found.push(declaration(
                    scan,
                    statement,
                    name,
                    annotation.clone(),
                    shape,
                ));
            } else if enumeration {
                return Ok(open());
            }
        }
    }
    let literals = enumeration.then(|| found.iter().map(|item| item.name.clone()).collect());
    let open = unresolved_fields(scan, (shaper, &hidden), node, bound, &found);
    let unresolved = !open.is_empty();
    found.extend(open);
    Ok(Attributes {
        declarations: found,
        literals,
        unresolved,
    })
}

/// False for `ClassVar`, `InitVar` and `KW_ONLY`: they state no field of an instance (AD-748).
fn instance_field(annotation: &Expr) -> bool {
    match annotation {
        Expr::Name(name) => !NO_FIELD.contains(&name.id.as_str()),
        Expr::Attribute(node) => !NO_FIELD.contains(&node.attr.as_str()),
        Expr::Subscript(node) => instance_field(&node.value) && instance_field(&node.slice),
        Expr::Tuple(node) => node.elts.iter().all(instance_field),
        Expr::StringLiteral(text) => ruff_python_parser::parse_expression(text.value.to_str())
            .is_ok_and(|parsed| instance_field(parsed.expr())),
        _ => true,
    }
}

/// The annotated fields without a resolved type. Each record states only that the field exists.
fn unresolved_fields(
    scan: &mut Reader<'_, '_>,
    (shaper, hidden): (&super::shapes::Shaper<'_>, &super::shape_names::Hidden<'_>),
    node: &StmtClassDef,
    bound: &Bound,
    resolved: &[AttributeDeclaration],
) -> Vec<AttributeDeclaration> {
    let mut found = Vec::new();
    for statement in &node.body {
        let Stmt::AnnAssign(field) = statement else {
            continue;
        };
        let Some(name) = plain_name(&field.target) else {
            continue;
        };
        if mangled(name)
            || !bound.sole(name, statement.start())
            || !instance_field(&field.annotation)
            || resolved.iter().any(|item| item.name == name)
        {
            continue;
        }
        let shape = shaper.shape(&field.annotation, hidden, 0);
        found.push(declaration(scan, statement, name, None, Some(shape)));
    }
    found
}

fn field_shape(
    statement: &Stmt,
    enumeration: bool,
    shaper: &super::shapes::Shaper<'_>,
    hidden: &super::shape_names::Hidden<'_>,
) -> Option<TypeShape> {
    match statement {
        _ if enumeration => Some(TypeShape::Nothing {}),
        Stmt::AnnAssign(field) => Some(shaper.shape(&field.annotation, hidden, 0)),
        _ => None,
    }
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
pub(super) fn open() -> Attributes {
    Attributes {
        declarations: Vec::new(),
        literals: None,
        unresolved: false,
    }
}

/// `__x` is `_A__x` at run time: the name is no member of the class under its written name.
pub(super) fn mangled(name: &str) -> bool {
    name.starts_with("__") && !name.ends_with("__")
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

/// `_class_attribute_declarations` for one name of one statement.
fn declaration(
    scan: &mut Reader<'_, '_>,
    statement: &Stmt,
    name: &str,
    annotation: Option<String>,
    shape: Option<TypeShape>,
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
        shape,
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
    attributes: &Attributes,
    methods: usize,
    postponed: bool,
) -> bool {
    if attributes.unresolved
        || !slots(&node.body).is_some_and(|names| names.is_empty())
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
        listed: None,
        schema_version: "1.0.0".to_owned(),
        status: if closed {
            InventoryStatus::Complete
        } else {
            InventoryStatus::Partial
        },
    }
}
