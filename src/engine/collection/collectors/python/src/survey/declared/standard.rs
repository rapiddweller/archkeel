// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The operations that a resolved standard binding proves in an annotation (AD-3986).

use std::collections::{HashMap, HashSet};

use archkeel_facts::envelope::Target;
use archkeel_facts::pyminor::PyMinor;
use archkeel_facts::type_shape::Binding;
use archkeel_facts::{ImportFact, Record};
use ruff_python_ast::{Expr, Operator, Stmt, StmtClassDef};

use super::kind;
use super::literals::{enum_member, value_key};
use super::shape_names::{Hidden, Names};
use crate::module::{first_part, Module};
use crate::survey::bound::Bound;
use crate::survey::class_writes::ClassWrites;
use crate::survey::hazards_split::RootShadows;
use ruff_text_size::Ranged;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Form {
    Guard,
    Base,
    AbcMeta,
    Protocol,
    Enum(EnumValues),
    Unique,
    TypedDict,
    RuntimeCheckable,
    Dataclass,
    TypeParameter,
    ParamSpec,
    NewType,
    TypeArgument,
    Union,
    Literal,
    Annotated,
    Callable,
    Leaf,
    Generic,
}

// CPython 3.10–3.13. Only public forms and their implementation modules.
// A changed import from a module invalidates the whole family of operations.
const VERIFIED: &[(&str, &str, u8, Form, &[&str])] = &[
    ("typing", "TYPE_CHECKING", 10, Form::Guard, &[]),
    ("abc", "ABC", 10, Form::Base, &[]),
    ("abc", "ABCMeta", 10, Form::AbcMeta, &[]),
    ("typing", "Protocol", 10, Form::Protocol, &["abc"]),
    (
        "dataclasses",
        "dataclass",
        10,
        Form::Dataclass,
        &["builtins"],
    ),
    ("enum", "Enum", 10, Form::Enum(EnumValues::Literal), &[]),
    ("enum", "StrEnum", 11, Form::Enum(EnumValues::Text), &[]),
    ("enum", "IntEnum", 10, Form::Enum(EnumValues::Integer), &[]),
    ("enum", "unique", 10, Form::Unique, &[]),
    ("typing", "TypedDict", 10, Form::TypedDict, &[]),
    (
        "typing",
        "runtime_checkable",
        10,
        Form::RuntimeCheckable,
        &["abc"],
    ),
    ("typing", "TypeVar", 10, Form::TypeParameter, &[]),
    ("typing", "ParamSpec", 10, Form::ParamSpec, &[]),
    ("typing", "TypeVarTuple", 11, Form::TypeParameter, &[]),
    ("typing", "NewType", 10, Form::NewType, &[]),
    ("typing", "Optional", 10, Form::TypeArgument, &[]),
    ("typing", "Union", 10, Form::Union, &[]),
    ("typing", "Unpack", 11, Form::TypeArgument, &[]),
    ("typing", "Literal", 10, Form::Literal, &[]),
    ("typing", "Annotated", 10, Form::Annotated, &[]),
    (
        "typing",
        "Callable",
        10,
        Form::Callable,
        &["abc", "collections.abc", "_collections_abc"],
    ),
    (
        "collections.abc",
        "Callable",
        10,
        Form::Callable,
        &["abc", "_collections_abc"],
    ),
    (
        "decimal",
        "Decimal",
        10,
        Form::Leaf,
        &["_decimal", "_pydecimal"],
    ),
    ("contextvars", "Token", 10, Form::Generic, &["_contextvars"]),
    ("pathlib", "Path", 10, Form::Leaf, &[]),
    ("os", "stat_result", 10, Form::Leaf, &["posix", "nt"]),
    ("os", "PathLike", 10, Form::Generic, &["abc", "types"]),
    ("logging", "Logger", 10, Form::Leaf, &[]),
    ("logging", "LogRecord", 10, Form::Leaf, &[]),
];

/// A name can retain a stronger role through assignments. A subscription result is only a leaf.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Value {
    Leaf,
    Generic,
    ParamSpec,
}

impl Value {
    pub(super) fn builtin(name: &str) -> Self {
        match name {
            "list" | "tuple" | "dict" | "set" | "frozenset" | "type" => Self::Generic,
            _ => Self::Leaf,
        }
    }

    pub(super) fn supports(self, required: Self) -> bool {
        required == Self::Leaf || self == required
    }
}

#[derive(Default)]
pub(in crate::survey) struct Proof {
    pub(super) guarded: HashMap<String, HashMap<String, String>>,
    invalidated: HashSet<String>,
    pub(super) forms: HashMap<String, Form>,
    pub(super) values: HashMap<String, Value>,
    pub(super) members: HashSet<String>,
}

impl Proof {
    pub(in crate::survey) fn guarded(&self, module: &str, name: &str) -> bool {
        self.guarded
            .get(module)
            .and_then(|names| names.get(name))
            .is_some_and(|target| self.reads(target, false))
    }

    pub(in crate::survey) fn invalidated(&self, target: &str) -> bool {
        self.invalidated.contains(target)
    }

    pub(in crate::survey) fn reads(&self, target: &str, head: bool) -> bool {
        self.value(target)
            .is_some_and(|kind| !head || kind == Value::Generic)
    }

    pub(super) fn value(&self, target: &str) -> Option<Value> {
        match self.forms.get(target) {
            Some(Form::Generic) => Some(Value::Generic),
            Some(Form::Leaf) => Some(Value::Leaf),
            _ => self.values.get(target).copied(),
        }
    }
}

fn verified_modules(
    by_module: &HashMap<&str, Vec<&Record<ImportFact>>>,
    targets: &[Target],
) -> HashSet<String> {
    let standard: HashMap<_, _> = targets
        .iter()
        .filter_map(|t| match t {
            Target::Builtin { name, .. } => Some((t.import_id(), name.as_str())),
            _ => None,
        })
        .collect();
    let mut verified: HashSet<_> = standard.values().map(|name| (*name).to_owned()).collect();
    for record in by_module.values().flatten() {
        let target = record.payload().data().target_module.as_str();
        if standard.get(record.fact_id()) != Some(&target) {
            verified.remove(target);
        }
    }
    verified
}

pub(super) fn verify(
    minor: PyMinor,
    targets: &[Target],
    shadows: &RootShadows,
    writes: &ClassWrites,
    modules: &[Module],
    by_module: &HashMap<&str, Vec<&Record<ImportFact>>>,
) -> (HashSet<String>, Proof) {
    let mut bases = HashSet::new();
    let mut proof = Proof::default();
    let roots: HashSet<_> = modules.iter().map(|m| first_part(&m.name)).collect();
    let stable = |name: &str| {
        !writes.can_replace_binding(name) && !shadows.shadows(name) && !roots.contains(name)
    };
    let verified = verified_modules(by_module, targets);
    for &(module, name, since, form, dependencies) in VERIFIED {
        let target = format!("{module}.{name}");
        if !writes.intact(module)
            || !writes.intact(name)
            || dependencies.iter().any(|dep| !writes.intact(dep))
        {
            proof.invalidated.insert(target);
            continue;
        }
        if minor.number() < since
            || !stable(first_part(module))
            || !dependencies.iter().all(|dep| stable(first_part(dep)))
            || !verified.contains(module)
        {
            continue;
        }
        if matches!(form, Form::Base | Form::Protocol) {
            bases.insert(target.clone());
        }
        proof.forms.insert(target, form);
    }
    (bases, proof)
}

pub(super) struct Reader<'a> {
    pub(super) names: &'a Names<'a>,
    pub(super) proof: &'a Proof,
    pub(super) writes: &'a ClassWrites,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum EnumValues {
    Literal,
    Text,
    Integer,
}

impl EnumValues {
    fn accepts(self, value: &Expr) -> bool {
        match self {
            Self::Literal => value.is_literal_expr(),
            Self::Text => matches!(value, Expr::StringLiteral(_)),
            Self::Integer => {
                matches!(value, Expr::NumberLiteral(n) if matches!(n.value, ruff_python_ast::Number::Int(_)))
            }
        }
    }
}

impl Reader<'_> {
    pub(super) fn dataclass(&self, expr: &Expr) -> bool {
        self.form(expr) == Some(Form::Dataclass)
    }
    pub(super) fn form(&self, expr: &Expr) -> Option<Form> {
        let Binding::Imported { target } = self.names.eager_binding(expr, &Hidden::default())
        else {
            return None;
        };
        self.proof.forms.get(&target).copied()
    }

    pub(super) fn definition<'a>(
        &self,
        stmt: &'a Stmt,
        deferred: bool,
    ) -> Option<(&'a str, Value)> {
        let (target, value) = match stmt {
            Stmt::ClassDef(node) if self.class(node, deferred) => {
                return Some((node.name.as_str(), Value::Leaf))
            }
            Stmt::Assign(node) => {
                let [target] = node.targets.as_slice() else {
                    return None;
                };
                (target, &*node.value)
            }
            Stmt::AnnAssign(node) => (&*node.target, node.value.as_deref()?),
            _ => return None,
        };
        let Expr::Name(name) = target else {
            return None;
        };
        let proven = match value {
            Expr::Call(call) if call.arguments.keywords.is_empty() => {
                match (self.form(&call.func)?, &*call.arguments.args) {
                    (Form::TypeParameter, [Expr::StringLiteral(_)]) => Value::Leaf,
                    (Form::ParamSpec, [Expr::StringLiteral(_)]) => Value::ParamSpec,
                    (Form::NewType, [Expr::StringLiteral(_), base])
                        if matches!(
                            self.names.eager_binding(base, &Hidden::default()),
                            Binding::Builtin { target } if !self.writes.can_replace_binding(&target)
                        ) =>
                    {
                        Value::Leaf
                    }
                    _ => return None,
                }
            }
            Expr::Name(_) | Expr::Attribute(_) => self.named_value(value)?,
            Expr::Subscript(_) | Expr::BinOp(_) if self.value(value) => Value::Leaf,
            _ => return None,
        };
        Some((name.id.as_str(), proven))
    }

    pub(super) fn class(&self, node: &StmtClassDef, deferred: bool) -> bool {
        let Some(args) = &node.arguments else {
            return false;
        };
        let members = Bound::of(&node.body);
        if node.type_params.is_some() || !kind::no_annotation_hooks(&members) {
            return false;
        }
        let form = match &*args.args {
            [base] => self.form(base),
            [mixin, base] if self.form(base) == Some(Form::Enum(EnumValues::Literal)) => {
                let Binding::Builtin { target } =
                    self.names.eager_binding(mixin, &Hidden::default())
                else {
                    return false;
                };
                if self.writes.can_write(&target) {
                    return false;
                }
                match target.as_str() {
                    "str" => Some(Form::Enum(EnumValues::Text)),
                    "int" => Some(Form::Enum(EnumValues::Integer)),
                    _ => return false,
                }
            }
            _ => return false,
        };
        let decorator = |form| matches!(&*node.decorator_list, [item] if self.form(&item.expression) == Some(form));
        match form {
            Some(Form::Enum(values)) => {
                let unique = decorator(Form::Unique);
                let mut seen = HashSet::new();
                args.keywords.is_empty()
                    && (node.decorator_list.is_empty() || unique)
                    && node.body.iter().all(|s| match s {
                        Stmt::Pass(_) => true,
                        Stmt::Expr(e) => matches!(&*e.value, Expr::StringLiteral(_)),
                        Stmt::FunctionDef(f) => {
                            !f.name.starts_with("__") && self.method(f, deferred)
                        }
                        _ => enum_member(s).is_some_and(|(name, value)| {
                            members.sole(name, s.start())
                                && values.accepts(value)
                                && (!unique || value_key(value).is_some_and(|key| seen.insert(key)))
                        }),
                    })
            }
            Some(Form::Protocol) => args.keywords.is_empty()
                && decorator(Form::RuntimeCheckable)
                && node.body.iter().all(|s| {
                    matches!(s, Stmt::Pass(_))
                        || matches!(s, Stmt::Expr(e) if matches!(&*e.value, Expr::StringLiteral(_)))
                        || matches!(s, Stmt::FunctionDef(f) if self.method(f,deferred))
                }),
            Some(Form::TypedDict) => {
                node.decorator_list.is_empty()
                    && args.keywords.iter().all(|k| {
                        k.arg.as_ref().is_some_and(|id| id.as_str() == "total")
                            && matches!(k.value, Expr::BooleanLiteral(_))
                    })
                    && node.body.iter().all(|s| match s {
                        Stmt::Pass(_) => true,
                        Stmt::Expr(e) => matches!(&*e.value, Expr::StringLiteral(_)),
                        Stmt::AnnAssign(a) => {
                            matches!(&*a.target, Expr::Name(_))
                                && a.value.is_none()
                                && self.value(&a.annotation)
                        }
                        _ => false,
                    })
            }
            _ => false,
        }
    }

    pub(super) fn method(&self, f: &ruff_python_ast::StmtFunctionDef, deferred: bool) -> bool {
        let inert = |expr: Option<&Expr>| {
            deferred
                || crate::survey::annotation_forms::inert_annotation(expr)
                || expr.is_some_and(|ty| self.value(ty))
        };
        f.type_params.is_none()
            && (f.decorator_list.is_empty()
                || matches!(f.decorator_list.as_slice(), [d]
                if matches!(&d.expression, Expr::Name(n) if matches!(n.id.as_str(),"property"|"classmethod"|"staticmethod")
                    && self.names.visible_builtin(&n.id) && !self.writes.can_write(&n.id))))
            && inert(f.returns.as_deref())
            && f.parameters
                .iter()
                .all(|p| p.default().is_none_or(Expr::is_literal_expr) && inert(p.annotation()))
    }

    fn named_value(&self, expr: &Expr) -> Option<Value> {
        self.binding_value(self.names.eager_binding(expr, &Hidden::default()))
    }

    fn binding_value(&self, binding: Binding) -> Option<Value> {
        match binding {
            Binding::Builtin { target } if !self.writes.mutates(&target) => {
                Some(Value::builtin(&target))
            }
            Binding::Imported { target } | Binding::Defined { target, .. } => {
                self.proof.value(&target)
            }
            _ => None,
        }
    }

    pub(super) fn value(&self, expr: &Expr) -> bool {
        match expr {
            Expr::Name(_) | Expr::Attribute(_) => self.named_value(expr).is_some(),
            Expr::NoneLiteral(_) | Expr::EllipsisLiteral(_) => true,
            Expr::BinOp(op) if op.op == Operator::BitOr => {
                self.value(&op.left) && self.value(&op.right)
            }
            Expr::Subscript(sub) => self.application(&sub.value, &sub.slice),
            _ => false,
        }
    }

    fn application(&self, head: &Expr, slice: &Expr) -> bool {
        let binding = self.names.eager_binding(head, &Hidden::default());
        let form = match &binding {
            Binding::Imported { target } => self.proof.forms.get(target).copied(),
            _ => None,
        }
        .or_else(|| (self.binding_value(binding) == Some(Value::Generic)).then_some(Form::Generic));
        form.is_some_and(|form| {
            form.arguments(slice, |arg, role| match role {
                Value::Leaf => self.value(arg),
                _ => self.named_value(arg) == Some(role),
            })
        })
    }
}

impl Form {
    pub(super) fn arguments(
        self,
        slice: &Expr,
        mut check: impl FnMut(&Expr, Value) -> bool,
    ) -> bool {
        let args = match slice {
            Expr::Tuple(t) => t.elts.as_slice(),
            other => std::slice::from_ref(other),
        };
        match self {
            Form::Literal => args.iter().all(Expr::is_literal_expr),
            Form::Annotated => {
                matches!(args, [ty, rest @ ..] if !rest.is_empty() && check(ty, Value::Leaf) && rest.iter().all(Expr::is_literal_expr))
            }
            Form::Callable => {
                let [params, ret] = args else { return false };
                let valid = match params {
                    Expr::List(items) => items.elts.iter().all(|t| check(t, Value::Leaf)),
                    Expr::EllipsisLiteral(_) => true,
                    _ => check(params, Value::ParamSpec),
                };
                valid && check(ret, Value::Leaf)
            }
            Form::TypeArgument => !slice.is_tuple_expr() && check(slice, Value::Leaf),
            Form::Union if args.is_empty() => false,
            Form::Union | Form::Generic => args.iter().all(|arg| check(arg, Value::Leaf)),
            _ => false,
        }
    }
}

impl Reader<'_> {
    pub(super) fn field_default(&self, value: &Expr, hidden: &Hidden<'_>) -> bool {
        match value {
            Expr::Call(call)
                if call.arguments.args.is_empty() && call.arguments.keywords.is_empty() =>
            {
                matches!(self.names.eager_binding(&call.func,hidden), Binding::Builtin {target} if target=="frozenset" && !self.writes.can_write(&target))
            }
            Expr::Attribute(a) if !self.writes.can_write(a.attr.as_str()) => {
                let Binding::Imported { target } = self.names.eager_binding(&a.value, hidden)
                else {
                    return false;
                };
                self.proof.members.contains(&format!("{target}.{}", a.attr))
            }
            _ => false,
        }
    }
}
