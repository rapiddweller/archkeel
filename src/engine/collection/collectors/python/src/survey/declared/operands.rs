// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The role a Python value supplies and the key a subscription requires (AD-3986).

use archkeel_facts::type_shape::Family;
use ruff_python_ast::Expr;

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

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum EnumValues {
    Literal,
    Text,
    Integer,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Value {
    Leaf,
    Generic,
    Fixed(usize),
    ParamSpec,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Need {
    Leaf,
    Head(usize),
    ParamSpec,
}

impl Value {
    pub(super) fn builtin(name: &str) -> Self {
        match name {
            "list" | "tuple" | "dict" | "set" | "frozenset" | "type" => Self::Generic,
            _ => Self::Leaf,
        }
    }

    pub(super) fn is_generic(self) -> bool {
        matches!(self, Self::Generic | Self::Fixed(_))
    }

    pub(super) fn supports(self, required: Need) -> bool {
        match required {
            Need::Leaf => true,
            Need::Head(count) => self == Self::Generic || self == Self::Fixed(count),
            Need::ParamSpec => self == Self::ParamSpec,
        }
    }
}

/// A shape can name a collection even when its implementation is not verified.
pub(super) const COLLECTIONS: &[(&str, Family)] = &[
    ("list", Family::Sequence),
    ("set", Family::Sequence),
    ("frozenset", Family::Sequence),
    ("tuple", Family::Sequence),
    ("dict", Family::Mapping),
    ("typing.List", Family::Sequence),
    ("typing.Set", Family::Sequence),
    ("typing.FrozenSet", Family::Sequence),
    ("typing.Tuple", Family::Sequence),
    ("typing.Sequence", Family::Sequence),
    ("typing.MutableSequence", Family::Sequence),
    ("typing.Iterable", Family::Sequence),
    ("typing.Iterator", Family::Sequence),
    ("typing.Collection", Family::Sequence),
    ("typing.AbstractSet", Family::Sequence),
    ("typing.MutableSet", Family::Sequence),
    ("typing.Deque", Family::Sequence),
    ("typing.Dict", Family::Mapping),
    ("typing.Mapping", Family::Mapping),
    ("typing.MutableMapping", Family::Mapping),
    ("typing.DefaultDict", Family::Mapping),
    ("typing.OrderedDict", Family::Mapping),
    ("typing_extensions.OrderedDict", Family::Mapping),
    ("collections.abc.Sequence", Family::Sequence),
    ("collections.abc.MutableSequence", Family::Sequence),
    ("collections.abc.Iterable", Family::Sequence),
    ("collections.abc.Iterator", Family::Sequence),
    ("collections.abc.Collection", Family::Sequence),
    ("collections.abc.Set", Family::Sequence),
    ("collections.abc.MutableSet", Family::Sequence),
    ("collections.abc.Mapping", Family::Mapping),
    ("collections.abc.MutableMapping", Family::Mapping),
    ("collections.deque", Family::Sequence),
    ("collections.defaultdict", Family::Mapping),
    ("collections.OrderedDict", Family::Mapping),
    ("typing_extensions.List", Family::Sequence),
    ("typing_extensions.Dict", Family::Mapping),
    ("typing_extensions.Sequence", Family::Sequence),
    ("typing_extensions.Mapping", Family::Mapping),
    ("typing_extensions.Iterable", Family::Sequence),
];

pub(super) fn collections() -> impl Iterator<Item = (&'static str, Value)> {
    COLLECTIONS.iter().map(|&(target, family)| {
        // Unlike builtin containers, typing's fixed-size aliases check arity at runtime.
        let kind = match (target.split_once('.'), family) {
            _ if target == "typing.Tuple" => Value::Generic,
            (Some(("typing", _)), Family::Mapping) => Value::Fixed(2),
            (Some(("typing", _)), Family::Sequence) => Value::Fixed(1),
            _ => Value::Generic,
        };
        (target, kind)
    })
}

fn arguments(slice: &Expr) -> &[Expr] {
    match slice {
        Expr::Tuple(t) => &t.elts,
        other => std::slice::from_ref(other),
    }
}

impl Need {
    pub(super) fn head(slice: &Expr) -> Self {
        Self::Head(arguments(slice).len())
    }
}

impl Form {
    pub(super) fn arguments(
        self,
        slice: &Expr,
        mut check: impl FnMut(&Expr, Need) -> bool,
    ) -> bool {
        let args = arguments(slice);
        match self {
            Form::Literal => args.iter().all(Expr::is_literal_expr),
            Form::Annotated => {
                matches!(args, [ty, rest @ ..] if !rest.is_empty() && check(ty, Need::Leaf) && rest.iter().all(Expr::is_literal_expr))
            }
            Form::Callable => {
                let [params, ret] = args else { return false };
                let valid = match params {
                    Expr::List(items) => items.elts.iter().all(|t| check(t, Need::Leaf)),
                    Expr::EllipsisLiteral(_) => true,
                    _ => check(params, Need::ParamSpec),
                };
                valid && check(ret, Need::Leaf)
            }
            Form::TypeArgument => !slice.is_tuple_expr() && check(slice, Need::Leaf),
            Form::Union if args.is_empty() => false,
            Form::Union | Form::Generic => args.iter().all(|arg| check(arg, Need::Leaf)),
            _ => false,
        }
    }
}
