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
    match (family, name, args, declared) {
        (Family::Sequence, "list" | "slice", [item], DeclaredType::List(inner))
        | (Family::Sequence, "set", [item], DeclaredType::Set(inner)) => {
            compare(inner, item, names)
        }
        (
            Family::Sequence,
            "list" | "slice",
            [TypeShape::Primitive { name, .. }],
            DeclaredType::Name(want),
        ) if name == "byte" && want == "bytes" => Compared::Same,
        (Family::Sequence, "list" | "slice", [item], DeclaredType::Name(want))
            if want == "bytes" =>
        {
            other(item)
        }
        (Family::Mapping, "map", [key, value], DeclaredType::Map(k, v)) => {
            all([compare(k, key, names), compare(v, value, names)])
        }
        (Family::Tuple, "tuple", _, DeclaredType::Tuple(items)) if args.len() == items.len() => {
            all(items.iter().zip(args).map(|(w, h)| compare(w, h, names)))
        }
        (Family::Sequence, "list" | "slice", _, DeclaredType::List(_))
        | (Family::Sequence, "set", _, DeclaredType::Set(_))
        | (Family::Mapping, "map", _, DeclaredType::Map(..)) => Compared::Unmapped,
        (Family::Sequence, "list" | "slice", _, DeclaredType::Name(want)) if want == "bytes" => {
            Compared::Unmapped
        }
        (Family::Tuple, "tuple", _, _)
        | (Family::Sequence, "list" | "slice" | "set", _, _)
        | (Family::Mapping, "map", _, _) => Compared::Differ,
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
        (Identity::Package(expected), Binding::Imported { target }) if *target == expected => {
            Compared::Same
        }
        (Identity::Definition(_), Binding::Defined { .. }) => Compared::Differ,
        (Identity::Package(_), Binding::Imported { target }) if matches!(target.split_once('#'), Some((p, n)) if !p.is_empty() && !n.is_empty() && !n.contains('#')) => {
            Compared::Differ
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
    let proven = match found {
        TypeShape::Collection { .. } | TypeShape::Nothing {} => true,
        TypeShape::Primitive { .. } => !holds_unknown(found),
        _ => false,
    };
    if proven {
        Compared::Differ
    } else {
        Compared::Unmapped
    }
}

fn compare_optional_union(
    inner: &DeclaredType,
    arms: &[&TypeShape],
    names: &Names<'_>,
) -> Compared {
    let others: Vec<&&TypeShape> = arms.iter().filter(|arm| !is_nullish(arm)).collect();
    let nullish = others.len() < arms.len();
    match (nullish, others.as_slice()) {
        (true, [one]) => compare(inner, one, names),
        (true, _) => Compared::Unmapped,
        (false, _) if arms.iter().all(|arm| other(arm) == Compared::Differ) => Compared::Differ,
        (false, _) => Compared::Unmapped,
    }
}

fn compare_union(declared: &DeclaredType, arms: &[&TypeShape], names: &Names<'_>) -> Compared {
    if arms.is_empty() {
        return Compared::Unmapped;
    }
    let nullish = arms.iter().any(|arm| is_nullish(arm));
    let unknown = arms.iter().any(|arm| holds_unknown(arm));
    match declared {
        DeclaredType::Optional(inner) => compare_optional_union(inner, arms, names),
        DeclaredType::Name(name) if name == "unit" => {
            all(arms.iter().map(|arm| compare(declared, arm, names)))
        }
        _ if nullish && !unknown => Compared::Differ,
        _ if arms.iter().all(|arm| other(arm) == Compared::Differ)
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
