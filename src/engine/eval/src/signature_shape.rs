// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Compare the contract with collector evidence. The spelling is only for findings.

use archkeel_contract::DeclaredType;
use archkeel_facts::type_shape::{Binding, Family, TypeShape};

use crate::annotation_core::{all, Compared};
use crate::type_names::{Identity, Names};

pub(super) fn compare(declared: &DeclaredType, found: &TypeShape, names: &Names<'_>) -> Compared {
    match found {
        TypeShape::Annotated { inner, .. } => return compare(declared, inner, names),
        TypeShape::Union { arms, .. } => return compare_union(declared, &flatten(arms), names),
        TypeShape::Collection {
            family,
            name,
            args,
            open_end: false,
            ..
        } => return collection(declared, *family, name, args, names),
        TypeShape::Collection { open_end: true, .. } => return Compared::Unmapped,
        TypeShape::Applied { head, args, .. } => {
            let TypeShape::Named {
                binding: Binding::Builtin { target },
                ..
            } = &**head
            else {
                return Compared::Unmapped;
            };
            return match (target.as_str(), args.as_slice(), declared) {
                ("result", [ok, err], DeclaredType::Result(value, error)) => {
                    all([compare(value, ok, names), compare(error, err, names)])
                }
                ("optional", [one], DeclaredType::Optional(inner)) => compare(inner, one, names),
                ("result", [_, _], _) | ("future" | "optional", [_], _) => Compared::Differ,
                _ => Compared::Unmapped,
            };
        }
        _ => {}
    }
    match (declared, found) {
        (DeclaredType::Name(name), TypeShape::Named { binding, .. }) if !scalar(name) => {
            compare_name(name, binding, names)
        }
        (DeclaredType::Name(name), TypeShape::Primitive { name: actual, .. })
            if scalar(name)
                && (name == actual
                    || actual == "byte" && name == "integer"
                    || actual == "numeric" && matches!(name.as_str(), "number" | "integer")) =>
        {
            Compared::Same
        }
        (DeclaredType::Name(name), TypeShape::Nothing {}) if name == "unit" => Compared::Same,
        (DeclaredType::Tuple(items), TypeShape::Primitive { name, .. })
            if items.is_empty() && name == "unit" =>
        {
            Compared::Same
        }
        _ => other(found),
    }
}

fn scalar(name: &str) -> bool {
    matches!(
        name,
        "bool" | "integer" | "number" | "text" | "bytes" | "unit"
    )
}

fn collection(
    declared: &DeclaredType,
    family: Family,
    name: &str,
    args: &[TypeShape],
    names: &Names<'_>,
) -> Compared {
    match (family, name, declared) {
        (Family::Sequence, "list" | "slice", DeclaredType::List(inner))
        | (Family::Sequence, "set", DeclaredType::Set(inner)) => match args {
            [item] => compare(inner, item, names),
            _ => Compared::Unmapped,
        },
        (Family::Sequence, "list" | "slice", DeclaredType::Name(want)) if want == "bytes" => {
            match args {
                [TypeShape::Primitive { name, .. }] if name == "byte" => Compared::Same,
                [item] => other(item),
                _ => Compared::Unmapped,
            }
        }
        (Family::Mapping, "map", DeclaredType::Map(k, v)) => match args {
            [key, value] => all([compare(k, key, names), compare(v, value, names)]),
            _ => Compared::Unmapped,
        },
        (Family::Tuple, "tuple", DeclaredType::Tuple(items)) if args.len() == items.len() => {
            all(items.iter().zip(args).map(|(w, h)| compare(w, h, names)))
        }
        (Family::Tuple, "tuple", _)
        | (Family::Sequence, "list" | "slice" | "set", _)
        | (Family::Mapping, "map", _) => Compared::Differ,
        _ => Compared::Unmapped,
    }
}

fn compare_name(name: &str, binding: &Binding, names: &Names<'_>) -> Compared {
    let Some(identity) = names.identity(name) else {
        return match binding {
            Binding::Builtin { target }
            | Binding::Defined { target, .. }
            | Binding::Imported { target }
                if target.rsplit('#').next() == Some(name) =>
            {
                Compared::Same
            }
            Binding::Unproven { cause } => Compared::Unproven(format!(
                "the evidence does not prove which `{name}` this is: {}",
                cause.as_str()
            )),
            Binding::Defined {
                definition_id: Some(_),
                ..
            } => Compared::Unproven(format!(
                "qualify `{name}` with its component to compare definition IDs"
            )),
            _ => Compared::Unmapped,
        };
    };
    match (identity, binding) {
        (Identity::Unproven(cause), _) => Compared::Unproven(format!("{name}: {cause}")),
        (_, Binding::Unproven { cause }) => {
            Compared::Unproven(format!("{name}: {}", cause.as_str()))
        }
        (
            _,
            Binding::Defined {
                definition_id: None,
                ..
            },
        ) => Compared::Unproven(format!("{name}: missing definition id")),
        (
            Identity::Definition(expected),
            Binding::Defined {
                definition_id: Some(actual),
                ..
            },
        ) if expected.has_fact_id(actual) => Compared::Same,
        (Identity::Definition(_), Binding::Defined { .. }) => Compared::Differ,
        (Identity::Package(expected), Binding::Imported { target }) => {
            match target.split_once('#') {
                None | Some(("", _) | (_, "")) => Compared::Unmapped,
                Some((_, name)) if name.contains('#') => Compared::Unmapped,
                Some(_) if *target == expected => Compared::Same,
                Some(_) => Compared::Differ,
            }
        }
        _ => Compared::Unmapped,
    }
}

fn holds_unknown(shape: &TypeShape) -> bool {
    match shape {
        TypeShape::Dynamic { .. } | TypeShape::Unannotated {} | TypeShape::Unreadable { .. } => {
            true
        }
        TypeShape::Primitive { name, .. } => {
            !scalar(name) && !matches!(name.as_str(), "numeric" | "char" | "byte")
        }
        _ => false,
    }
}

fn flatten(arms: &[TypeShape]) -> Vec<&TypeShape> {
    let mut flat = Vec::with_capacity(arms.len());
    for arm in arms {
        match arm {
            TypeShape::Union { arms, .. } => flat.extend(flatten(arms)),
            other => flat.push(other),
        }
    }
    flat
}

fn is_nullish(shape: &TypeShape) -> bool {
    matches!(shape, TypeShape::Nothing {})
}

fn other(found: &TypeShape) -> Compared {
    match found {
        TypeShape::Collection { .. } | TypeShape::Nothing {} => Compared::Differ,
        TypeShape::Primitive { .. } if !holds_unknown(found) => Compared::Differ,
        _ => Compared::Unmapped,
    }
}

fn compare_union(declared: &DeclaredType, arms: &[&TypeShape], names: &Names<'_>) -> Compared {
    if arms.is_empty() {
        return Compared::Unmapped;
    }
    let nullish = arms.iter().any(|arm| is_nullish(arm));
    let known = arms.iter().all(|arm| other(arm) == Compared::Differ);
    match declared {
        DeclaredType::Optional(inner) if nullish => {
            let mut values = arms.iter().filter(|arm| !is_nullish(arm));
            match (values.next(), values.next()) {
                (Some(one), None) => compare(inner, one, names),
                _ => Compared::Unmapped,
            }
        }
        DeclaredType::Optional(_) if known => Compared::Differ,
        DeclaredType::Name(name) if name == "unit" => {
            all(arms.iter().map(|arm| compare(declared, arm, names)))
        }
        _ if nullish && !arms.iter().any(|arm| holds_unknown(arm)) => Compared::Differ,
        _ if known
            && arms
                .iter()
                .any(|arm| compare(declared, arm, names) == Compared::Differ) =>
        {
            Compared::Differ
        }
        _ => Compared::Unmapped,
    }
}

#[cfg(test)]
#[path = "../tests/unit/signature_shape_ts_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/unit/signature_shape_ts_eval_tests.rs"]
mod eval_tests;

#[cfg(test)]
#[path = "../tests/unit/signature_shape_ts_nested_tests.rs"]
mod nested_eval_tests;

#[cfg(test)]
#[path = "../tests/unit/signature_shape_ts_opaque_tests.rs"]
mod opaque_tests;
