// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The comparison of a `DeclaredType` with the written TypeScript type that the compiler read.
//!
//! The collector publishes the written type as a `TypeShape`. This module never parses a text. A
//! form that the collector does not represent arrives as a name with an unproven binding, and its
//! result is `Unmapped`, never a guessed `Differ`.

use archkeel_contract::DeclaredType;
use archkeel_facts::type_shape::{Binding, Family, TypeShape};

use crate::annotation_core::{all, builtin, Compared};
use crate::type_names::{Identity, Names};

/// Compare a declared type with a written TypeScript type.
pub(crate) fn compare(declared: &DeclaredType, found: &TypeShape, names: &Names<'_>) -> Compared {
    match found {
        TypeShape::Union { arms, .. } => return compare_union(declared, &flatten(arms), names),
        found if holds_unknown(found) => return Compared::Unmapped,
        _ => {}
    }
    match declared {
        DeclaredType::Name(name) if builtin(name).is_some() => {
            if builtin_matches(name, found) {
                Compared::Same
            } else {
                other(found)
            }
        }
        DeclaredType::Name(_) if other(found) == Compared::Differ => Compared::Differ,
        DeclaredType::Name(name) => match found {
            TypeShape::Named { binding, .. } => compare_name(name, binding, names),
            _ => Compared::Unmapped,
        },
        DeclaredType::Optional(_) => other(found),
        DeclaredType::List(inner) => match found {
            TypeShape::Collection {
                family: Family::Sequence,
                args,
                ..
            } if args.len() == 1 => compare(inner, &args[0], names),
            _ => other(found),
        },
        DeclaredType::Map(key, value) => match found {
            TypeShape::Collection {
                family: Family::Mapping,
                args,
                ..
            } if args.len() == 2 => all([
                compare(key, &args[0], names),
                compare(value, &args[1], names),
            ]),
            _ => other(found),
        },
        DeclaredType::Tuple(items) => match found {
            TypeShape::Collection {
                family: Family::Tuple,
                args,
                ..
            } if args.len() == items.len() => {
                all(items.iter().zip(args).map(|(w, h)| compare(w, h, names)))
            }
            TypeShape::Collection {
                family: Family::Tuple,
                ..
            } => Compared::Differ,
            _ => other(found),
        },
        DeclaredType::Result(..) | DeclaredType::Set(_) => Compared::Unmapped,
    }
}

/// Compare a declared return type with the return type of a TypeScript `async` function: the
/// compiler-proven `Promise<T>` wraps the type `T` that the declaration states.
pub(crate) fn compare_async_return(
    declared: &DeclaredType,
    found: &TypeShape,
    names: &Names<'_>,
) -> Compared {
    match found {
        TypeShape::Applied { head, args, .. } if is_library(head, "Promise") && args.len() == 1 => {
            compare(declared, &args[0], names)
        }
        _ if other(found) == Compared::Differ => Compared::Differ,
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
        _ => Compared::Differ,
    }
}

fn is_library(shape: &TypeShape, name: &str) -> bool {
    matches!(shape, TypeShape::Named { binding: Binding::Builtin { target }, .. } if target == name)
}

/// A form that holds any value, or a scalar that the table of declared builtins has no name for.
fn holds_unknown(shape: &TypeShape) -> bool {
    match shape {
        TypeShape::Dynamic { .. } => true,
        TypeShape::Primitive { name, .. } => {
            matches!(name.as_str(), "bigint" | "symbol" | "object")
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

fn builtin_matches(declared: &str, found: &TypeShape) -> bool {
    match (declared, found) {
        ("bool", TypeShape::Primitive { name, .. }) => name == "boolean",
        ("integer" | "number", TypeShape::Primitive { name, .. }) => name == "number",
        ("text", TypeShape::Primitive { name, .. }) => name == "string",
        ("bytes", found) => is_library(found, "Uint8Array"),
        ("unit", TypeShape::Nothing {}) => true,
        ("unit", TypeShape::Primitive { name, .. }) => name == "void",
        _ => false,
    }
}

/// A written type that is proven to be another type than any declared name: a scalar, an array, a
/// tuple, a map or a promise. Any other form is not mapped.
fn other(found: &TypeShape) -> Compared {
    let proven = match found {
        TypeShape::Collection { .. } | TypeShape::Nothing {} => true,
        TypeShape::Primitive { name, .. } => {
            matches!(name.as_str(), "boolean" | "number" | "string" | "void")
        }
        TypeShape::Named { .. } => is_library(found, "Uint8Array"),
        TypeShape::Applied { head, args, .. } => is_library(head, "Promise") && args.len() == 1,
        TypeShape::Union { arms, .. } => {
            let arms = flatten(arms);
            return if arms.iter().any(|arm| holds_unknown(arm)) {
                Compared::Unmapped
            } else if arms.iter().any(|arm| is_nullish(arm))
                || arms.iter().all(|arm| other(arm) == Compared::Differ)
            {
                Compared::Differ
            } else {
                Compared::Unmapped
            };
        }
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
    let nullish = arms.iter().any(|arm| is_nullish(arm));
    let unknown = arms.iter().any(|arm| holds_unknown(arm));
    match declared {
        DeclaredType::Optional(inner) => compare_optional_union(inner, arms, names),
        DeclaredType::Name(name) if name == "unit" => {
            all(arms.iter().map(|arm| compare(declared, arm, names)))
        }
        DeclaredType::Result(..) | DeclaredType::Set(_) => Compared::Unmapped,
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
