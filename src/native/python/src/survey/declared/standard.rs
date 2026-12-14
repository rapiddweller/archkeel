// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The operations that a resolved standard binding proves in an annotation (AD-3986).

use std::collections::{HashMap, HashSet};

use archkeel_facts::envelope::Target;
use archkeel_facts::pyminor::PyMinor;
use archkeel_facts::type_shape::Binding;
use archkeel_facts::{ImportFact, Record};
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, Operator, Stmt, StmtClassDef};
use ruff_text_size::Ranged;

use super::shape_names::{Hidden, Names};
use super::{dataclass, kind, shapes};
use crate::module::{first_part, Module};
use crate::survey::class_writes::{future_annotations, ClassWrites};
use crate::survey::{binders::Binders, bound::Bound, hazards_split::RootShadows};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Form {
    Base,
    Protocol,
    Enum,
    Unique,
    TypedDict,
    RuntimeCheckable,
    Dataclass,
    TypeVar,
    Literal,
    Annotated,
    Callable,
    Leaf,
    Generic,
}

// CPython 3.10–3.13. Check the named object, its module and all additional dependencies.
const ENUM: &[&str] = &["Enum", "EnumMeta", "EnumType"];
const TYPED_DICT: &[&str] = &[
    "_TypedDictMeta",
    "_TypedDict",
    "_type_check",
    "_type_convert",
];
const TYPING_UNION: &[&str] = &[
    "Union",
    "_SpecialForm",
    "_UnionGenericAlias",
    "_GenericAlias",
];
const TYPE_VAR: &[&str] = &[
    "_BoundVarianceMixin",
    "_Final",
    "_type_check",
    "_type_convert",
];
const VERIFIED: &[(&str, &str, u8, Form, &[&str])] = &[
    ("abc", "ABC", 10, Form::Base, &["ABCMeta"]),
    (
        "typing",
        "Protocol",
        10,
        Form::Protocol,
        &[
            "ABCMeta",
            "_ProtocolMeta",
            "Generic",
            "_GenericAlias",
            "_generic_class_getitem",
        ],
    ),
    (
        "dataclasses",
        "dataclass",
        10,
        Form::Dataclass,
        &["_process_class", "_add_slots", "__code__", "type"],
    ),
    ("enum", "Enum", 10, Form::Enum, ENUM),
    ("enum", "StrEnum", 11, Form::Enum, ENUM),
    ("enum", "IntEnum", 10, Form::Enum, ENUM),
    ("enum", "unique", 10, Form::Unique, &["__code__"]),
    ("typing", "TypedDict", 10, Form::TypedDict, TYPED_DICT),
    (
        "typing",
        "runtime_checkable",
        10,
        Form::RuntimeCheckable,
        &["Protocol", "_ProtocolMeta", "ABCMeta", "__code__"],
    ),
    ("typing", "TypeVar", 10, Form::TypeVar, TYPE_VAR),
    (
        "typing",
        "Literal",
        10,
        Form::Literal,
        &[
            "_LiteralSpecialForm",
            "_LiteralGenericAlias",
            "_flatten_literal_params",
            "_value_and_type_iter",
        ],
    ),
    (
        "typing",
        "Annotated",
        10,
        Form::Annotated,
        &["_AnnotatedAlias", "_type_check", "_type_convert"],
    ),
    (
        "typing",
        "Callable",
        10,
        Form::Callable,
        &[
            "_CallableType",
            "_type_check",
            "_type_convert",
            "_CallableGenericAlias",
            "ABCMeta",
        ],
    ),
    (
        "collections.abc",
        "Callable",
        10,
        Form::Callable,
        &["_CallableGenericAlias", "ABCMeta", "_collections_abc"],
    ),
    (
        "decimal",
        "Decimal",
        10,
        Form::Leaf,
        &["_decimal", "_pydecimal"],
    ),
    ("contextvars", "Token", 10, Form::Generic, &["_contextvars"]),
    ("pathlib", "Path", 10, Form::Leaf, &["PurePath", "PathBase"]),
    ("os", "stat_result", 10, Form::Leaf, &["posix", "nt"]),
    (
        "os",
        "PathLike",
        10,
        Form::Generic,
        &["GenericAlias", "ABCMeta", "ABC"],
    ),
    ("logging", "Logger", 10, Form::Leaf, &[]),
    ("logging", "LogRecord", 10, Form::Leaf, &[]),
];

#[derive(Default)]
pub(in crate::survey) struct Proof {
    invalidated: HashSet<String>,
    forms: HashMap<String, Form>,
    leaves: HashSet<String>,
}

impl Proof {
    pub(in crate::survey) fn invalidated(&self, target: &str) -> bool {
        self.invalidated.contains(target)
    }

    pub(in crate::survey) fn reads(&self, target: &str, head: bool) -> bool {
        matches!(self.forms.get(target), Some(Form::Generic))
            || !head
                && (self.leaves.contains(target)
                    || matches!(self.forms.get(target), Some(Form::Leaf)))
    }
}

type Files<'a> = (
    (&'a [Module], &'a [Binders], &'a [Bound]),
    &'a HashSet<String>,
);

// Passing the module itself to another function exposes all of its bindings.
struct Exposure<'a> {
    modules: HashMap<&'a str, &'a str>,
    escaped: HashSet<String>,
}

impl<'a> Visitor<'a> for Exposure<'_> {
    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Attribute(a) if matches!(&*a.value, Expr::Name(_)) => {}
            Expr::Name(n) => {
                if let Some(module) = self.modules.get(n.id.as_str()) {
                    self.escaped.insert((*module).to_owned());
                }
            }
            _ => visitor::walk_expr(self, expr),
        }
    }
}

fn verified_modules(
    modules: &[Module],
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
    let mut exposure = Exposure {
        modules: HashMap::new(),
        escaped: HashSet::new(),
    };
    for module in modules {
        exposure.modules.clear();
        for record in by_module.get(module.name.as_str()).into_iter().flatten() {
            let data = record.payload().data();
            let target = data.target_module.as_str();
            if standard.get(record.fact_id()) != Some(&target) {
                verified.remove(target);
            } else if let (None, Some(binding)) = (&data.symbol, &data.binding) {
                exposure.modules.insert(binding, target);
            }
        }
        if !exposure.modules.is_empty() {
            exposure.visit_body(&module.tree.body);
        }
    }
    verified.retain(|name| !exposure.escaped.contains(name));
    verified
}

pub(in crate::survey) fn standard(
    minor: PyMinor,
    targets: &[Target],
    (shadows, writes, complete): (&RootShadows, &ClassWrites, bool),
    imports: &[Record<ImportFact>],
    sets: (&HashSet<String>, &HashSet<String>),
    ((modules, binders, bounds), written): Files<'_>,
) -> (HashSet<String>, Proof) {
    let mut bases = HashSet::new();
    let mut proof = Proof::default();
    if !complete
        || !(10..=13).contains(&minor.number())
        || shadows.shadows("abc")
        || writes.can_replace_binding("abc")
    {
        return (bases, proof);
    }
    let roots: HashSet<_> = modules.iter().map(|m| first_part(&m.name)).collect();
    let stable = |name: &str| {
        !writes.can_replace_binding(name) && !shadows.shadows(name) && !roots.contains(name)
    };
    let by_module = shapes::imports_by_module(imports);
    let verified = verified_modules(modules, &by_module, targets);
    for &(module, name, since, form, dependencies) in VERIFIED {
        let target = format!("{module}.{name}");
        let union = module == "typing"
            && matches!(
                form,
                Form::TypeVar | Form::Callable | Form::Annotated | Form::Literal
            );
        let mut inputs = dependencies
            .iter()
            .chain(TYPING_UNION.iter().filter(|_| union));
        if writes.mutates(module)
            || writes.mutates(name)
            || inputs.clone().any(|dep| writes.mutates(dep))
        {
            proof.invalidated.insert(target);
            continue;
        }
        if minor.number() < since
            || !stable(first_part(module))
            || !inputs.all(|dep| stable(dep))
            || !verified.contains(module)
        {
            continue;
        }
        if matches!(form, Form::Base | Form::Protocol) {
            bases.insert(target.clone());
        }
        proof.forms.insert(target, form);
    }
    if !dataclass::intact(modules, targets, writes, imports, sets) {
        proof.forms.retain(|_, form| *form != Form::Dataclass);
    }
    for ((module, binder), bound) in modules.iter().zip(binders).zip(bounds) {
        if written.contains(&module.name) {
            continue;
        }
        let names = shapes::module_names(module, binder, bound, &by_module, sets);
        let reader = Reader {
            names: &names,
            proof: &proof,
            writes,
        };
        let found = reader.definitions(module, bound, &mut bases);
        proof.leaves.extend(found);
    }
    (bases, proof)
}

pub(super) struct Reader<'a> {
    pub(super) names: &'a Names<'a>,
    pub(super) proof: &'a Proof,
    pub(super) writes: &'a ClassWrites,
}

impl Reader<'_> {
    fn definitions(
        &self,
        module: &Module,
        bound: &Bound,
        bases: &mut HashSet<String>,
    ) -> Vec<String> {
        let mut found = Vec::new();
        let deferred = future_annotations(&module.tree);
        for (name, target) in self.names.imported_names() {
            if matches!(
                self.proof.forms.get(target),
                Some(Form::Leaf | Form::Generic)
            ) && !self.writes.can_replace_binding(name)
            {
                found.push(format!("{}.{name}", module.name));
            }
        }
        for stmt in &module.tree.body {
            let name = match stmt {
                Stmt::ClassDef(node)
                    if bound.sole(node.name.as_str(), stmt.start())
                        && !self.writes.can_replace_binding(node.name.as_str())
                        && dataclass::proven(node, deferred, self) =>
                {
                    bases.insert(format!("{}.{}", module.name, node.name));
                    continue;
                }
                _ => self.definition(stmt, deferred),
            };
            let Some(name) = name else {
                continue;
            };
            if bound.sole(name, stmt.start()) && !self.writes.can_replace_binding(name) {
                found.push(format!("{}.{name}", module.name));
            }
        }
        found
    }

    pub(super) fn dataclass(&self, expr: &Expr) -> bool {
        self.form(expr) == Some(Form::Dataclass)
    }
    fn form(&self, expr: &Expr) -> Option<Form> {
        let Binding::Imported { target } = self.names.binding(expr, &Hidden::default()) else {
            return None;
        };
        self.proof.forms.get(&target).copied()
    }

    fn definition<'a>(&self, stmt: &'a Stmt, deferred: bool) -> Option<&'a str> {
        let (target, value) = match stmt {
            Stmt::ClassDef(node) if self.class(node, deferred) => return Some(node.name.as_str()),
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
            Expr::Call(call) => {
                self.form(&call.func) == Some(Form::TypeVar)
                    && matches!(&*call.arguments.args, [Expr::StringLiteral(_)])
                    && call.arguments.keywords.is_empty()
            }
            Expr::Name(_) | Expr::Attribute(_) | Expr::Subscript(_) | Expr::BinOp(_) => {
                self.value(value)
            }
            _ => false,
        };
        proven.then_some(name.id.as_str())
    }

    fn class(&self, node: &StmtClassDef, deferred: bool) -> bool {
        let Some(args) = &node.arguments else {
            return false;
        };
        if node.type_params.is_some() || !kind::no_annotation_hooks(node) {
            return false;
        }
        let base = match &*args.args {
            [base] => base,
            [mixin, base]
                if self.form(base) == Some(Form::Enum)
                    && matches!(self.names.binding(mixin, &Hidden::default()), Binding::Builtin {target} if matches!(target.as_str(),"str"|"int") && !self.writes.can_write(&target)) =>
            {
                base
            }
            _ => return false,
        };
        let decorator = |form| matches!(&*node.decorator_list, [item] if self.form(&item.expression) == Some(form));
        match self.form(base) {
            Some(Form::Enum) => args.keywords.is_empty()
                && (node.decorator_list.is_empty() || decorator(Form::Unique))
                && node.body.iter().all(|s| {
                    matches!(s, Stmt::Pass(_))
                        || matches!(s, Stmt::Expr(e) if matches!(&*e.value, Expr::StringLiteral(_)))
                        || matches!(s, Stmt::Assign(a) if matches!(a.targets.as_slice(), [Expr::Name(_)]) && a.value.is_literal_expr())
                        || matches!(s, Stmt::FunctionDef(f) if self.method(f,deferred))
                }),
            Some(Form::Protocol) => args.keywords.is_empty() && decorator(Form::RuntimeCheckable)
                && node.body.iter().all(|s| matches!(s, Stmt::Pass(_))
                    || matches!(s, Stmt::Expr(e) if matches!(&*e.value, Expr::StringLiteral(_)))
                    || matches!(s, Stmt::FunctionDef(f) if self.method(f,deferred))),
            Some(Form::TypedDict) => {
                node.decorator_list.is_empty()
                    && args.keywords.iter().all(|k| {
                        k.arg.as_ref().is_some_and(|id| id.as_str() == "total")
                            && matches!(k.value, Expr::BooleanLiteral(_))
                    })
                    && node.body.iter().all(|s| match s {
                        Stmt::Pass(_) => true,
                        Stmt::Expr(e) => matches!(&*e.value, Expr::StringLiteral(_)),
                        Stmt::AnnAssign(a) => matches!(&*a.target, Expr::Name(_)) && a.value.is_none() && self.value(&a.annotation),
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

    pub(super) fn value(&self, expr: &Expr) -> bool {
        match expr {
            Expr::Name(_) | Expr::Attribute(_) => {
                match self.names.binding(expr, &Hidden::default()) {
                    Binding::Builtin { target } => !self.writes.can_replace_binding(&target),
                    Binding::Imported { target } => matches!(
                        self.proof.forms.get(&target),
                        Some(Form::Leaf | Form::Generic)
                    ),
                    _ => false,
                }
            }
            Expr::NoneLiteral(_) | Expr::EllipsisLiteral(_) => true,
            Expr::BinOp(op) if op.op == Operator::BitOr => {
                self.value(&op.left) && self.value(&op.right)
            }
            Expr::Subscript(sub) => self.application(&sub.value, &sub.slice),
            _ => false,
        }
    }

    fn application(&self, head: &Expr, slice: &Expr) -> bool {
        let args = match slice {
            Expr::Tuple(t) => t.elts.as_slice(),
            other => std::slice::from_ref(other),
        };
        match self.form(head) {
            Some(Form::Literal) => args.iter().all(Expr::is_literal_expr),
            Some(Form::Annotated) => {
                matches!(args, [ty, rest @ ..] if !rest.is_empty() && self.value(ty) && rest.iter().all(Expr::is_literal_expr))
            }
            Some(Form::Callable) => {
                matches!(args, [Expr::List(params), ret] if params.elts.iter().all(|t| self.value(t)) && self.value(ret))
            }
            Some(Form::Generic) => args.iter().all(|arg| self.value(arg)),
            _ => {
                matches!(self.names.binding(head, &Hidden::default()), Binding::Builtin {target}
                if matches!(target.as_str(), "list" | "tuple" | "dict" | "set" | "frozenset" | "type")
                    && !self.writes.can_replace_binding(&target))
                    && args.iter().all(|arg| self.value(arg))
            }
        }
    }
}
