// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Classify the leaves and gaps of one written boundary type (AD-550).
//!
//! The reader uses the shape and the bindings that the collector proved. It records leaves
//! that can break the rule, such as a class outside every `public` list. It records gaps when
//! evidence is missing, such as an unbound name or a missing annotation.

use std::collections::HashSet;

use archkeel_facts::standard::Wrapped;
use archkeel_facts::type_shape::{Binding, Family, TypeShape, Unproven};
use archkeel_facts::vocab::ClassKind;

use crate::boundary_facts::{
    positions_of, standard_of, wrapped_of, BoundaryFacts, Entry, Origin, Standard,
};

#[path = "boundary_position_outcome.rs"]
mod outcome;
pub(crate) use outcome::{GapCause, GapRow};

/// One leaf that can break the rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Leaf {
    /// The text of the leaf as written.
    pub text: String,
    /// Why the leaf can break the rule.
    pub why: String,
    /// How many collections hold the leaf: 0 for the position itself.
    pub depth: u32,
    /// A broad type (a mapping, `object`): the only kind that an exact exception can allow.
    pub broad: bool,
}

/// The leaves, gaps and premise use of one shape.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ShapeFindings {
    pub(crate) leaves: Vec<Leaf>,
    pub(crate) gaps: Vec<(GapCause, String)>,
    /// True when a leaf is allowed only under the premise `standard_library_unchanged` (AD-782).
    pub(crate) assumed: bool,
}

impl ShapeFindings {
    fn merge(&mut self, other: Self) {
        self.leaves.extend(other.leaves);
        self.gaps.extend(other.gaps);
        self.assumed |= other.assumed;
    }

    fn gap(cause: GapCause, text: &str) -> Self {
        Self {
            leaves: Vec::new(),
            gaps: vec![(cause, text.to_owned())],
            assumed: false,
        }
    }
}

/// What the reader has walked: the names on the current path (a cycle stops there) and
/// the number of alias bodies read, so that a few aliases that repeat each other cannot cost an
/// exponential walk.
#[derive(Default)]
pub(crate) struct Walk {
    paths: HashSet<String>,
    aliases: u32,
}

/// The most alias bodies that one position reads before the rest is a gap.
const ALIAS_BUDGET: u32 = 256;

/// The words of a gap that the premise `standard_library_unchanged` would close (AD-782).
pub(crate) const NEEDS_PREMISE: &str =
    "it counts only under the contract premise standard_library_unchanged";

/// What a name can reach: the records, the names that a `public` list declares and the modules of
/// the scan.
pub(crate) struct Surface<'a> {
    pub(crate) facts: &'a BoundaryFacts,
    /// The qualified names of the definitions that some component declares.
    pub(crate) declared: &'a HashSet<String>,
    pub(crate) scanned: &'a HashSet<&'a str>,
    /// True when the contract declares the premise `standard_library_unchanged` (AD-782).
    pub(crate) premise: bool,
}

/// Classify the shape of one position, keyed `<qualified name>:<position>`. A collection or a
/// special form that the shape reads by its qualified name (`typing.List`, `typing.Optional`)
/// counts only under the premise `standard_library_unchanged` and while the repository leaves the
/// name unchanged (#1718); otherwise the position is a gap that names why.
pub(crate) fn classify_position(
    shape: &TypeShape,
    surface: &Surface<'_>,
    key: &str,
) -> ShapeFindings {
    classify_position_seen(shape, surface, key, &mut Walk::default())
}

/// Classify a position while preserving the dataclass path for recursive field types.
fn classify_position_seen(
    shape: &TypeShape,
    surface: &Surface<'_>,
    key: &str,
    seen: &mut Walk,
) -> ShapeFindings {
    let mut assumed = false;
    for name in positions_of(surface.facts, key).into_iter().flatten() {
        let gate = standard(name, name, surface);
        if !Vec::is_empty(&gate.gaps) {
            return gate;
        }
        assumed |= gate.assumed;
    }
    let mut found = classify_shape(shape, surface, 0, seen);
    found.assumed |= assumed;
    found
}

/// Classify a shape while keeping the dataclass types on the current field path.
fn classify_shape(
    shape: &TypeShape,
    surface: &Surface<'_>,
    depth: u32,
    seen: &mut Walk,
) -> ShapeFindings {
    match shape {
        TypeShape::Unannotated {} => ShapeFindings::gap(GapCause::MissingAnnotation, ""),
        TypeShape::Nothing {} | TypeShape::Primitive { .. } => ShapeFindings::default(),
        TypeShape::Dynamic { text, name } if name == "Any" => {
            ShapeFindings::gap(GapCause::AnyType, text)
        }
        TypeShape::Dynamic { text, .. } => broad(text, "a type that holds anything", depth),
        TypeShape::Collection {
            text, family, args, ..
        } => {
            let mut found = ShapeFindings::default();
            if *family == Family::Mapping {
                found.merge(broad(text, "a mapping is an open record", depth));
            } else if args.is_empty() {
                found.merge(ShapeFindings::gap(GapCause::Generic, text));
            }
            for arg in args {
                found.merge(classify_shape(arg, surface, depth + 1, seen));
            }
            found
        }
        TypeShape::Union { arms, .. } => {
            let mut found = ShapeFindings::default();
            for arm in arms {
                found.merge(classify_shape(arm, surface, depth, seen));
            }
            found
        }
        TypeShape::Literal { text, plain } => {
            if *plain {
                ShapeFindings::default()
            } else {
                ShapeFindings::gap(GapCause::Other, text)
            }
        }
        TypeShape::Annotated { inner, .. } => classify_shape(inner, surface, depth, seen),
        TypeShape::Named { text, binding } => named(text, binding, (surface, depth), seen),
        // The head is a type that this reading does not model (`Callable`, a user generic): what
        // it holds is not read, so no leaf of it is a violation either.
        TypeShape::Applied { text, .. } => ShapeFindings::gap(GapCause::Generic, text),
        TypeShape::Forward { text } => ShapeFindings::gap(GapCause::ForwardReference, text),
        TypeShape::Unreadable { text, .. } => ShapeFindings::gap(GapCause::Other, text),
    }
}

fn broad(text: &str, why: &str, depth: u32) -> ShapeFindings {
    ShapeFindings {
        leaves: vec![Leaf {
            text: text.to_owned(),
            why: why.to_owned(),
            depth,
            broad: true,
        }],
        gaps: Vec::new(),
        assumed: false,
    }
}

fn named(
    text: &str,
    binding: &Binding,
    (surface, depth): (&Surface<'_>, u32),
    seen: &mut Walk,
) -> ShapeFindings {
    match binding {
        Binding::Unproven { cause } => ShapeFindings::gap(
            match cause {
                Unproven::Dotted => GapCause::DottedName,
                Unproven::StarImport
                | Unproven::Hidden
                | Unproven::NotSole
                | Unproven::UnreadImport
                | Unproven::Unbound => GapCause::UnresolvedName,
                Unproven::LazyClassNamespace => GapCause::LazyClassNamespace,
            },
            text,
        ),
        Binding::Builtin { .. } => ShapeFindings::gap(GapCause::Other, text),
        Binding::Defined { target } | Binding::Imported { target } => {
            reached(text, target, (surface, depth), seen)
        }
    }
}

/// The findings for a name that the collector bound to `target`.
fn reached(
    text: &str,
    target: &str,
    (surface, depth): (&Surface<'_>, u32),
    seen: &mut Walk,
) -> ShapeFindings {
    match surface.facts.origin_of(target) {
        Origin::Defined(name, Entry::Class(class)) => {
            if class.kind == Some(ClassKind::Enum) {
                ShapeFindings::default()
            } else if surface.declared.contains(name) {
                dataclass_fields(text, name, surface, seen)
                    .unwrap_or_else(|| ShapeFindings::gap(GapCause::FieldWalk, text))
            } else {
                undeclared_class(text, false)
            }
        }
        // An explicit alias with a plain body also has a symbol record: its form is read the same.
        Origin::Defined(name, Entry::Value) => match wrapped_of(surface.facts, name) {
            Some(Wrapped::Alias { shape }) => alias(text, (name, shape), (surface, depth), seen),
            _ => ShapeFindings::gap(GapCause::Alias, text),
        },
        Origin::Defined(_, Entry::Callable(_)) | Origin::Module => {
            ShapeFindings::gap(GapCause::Other, text)
        }
        Origin::Missing {
            module,
            qualified,
            blocked,
        } => {
            if !surface.scanned.contains(module.as_str()) {
                return standard(text, &qualified, surface);
            }
            match wrapped_of(surface.facts, &qualified) {
                Some(Wrapped::Unread(reason)) => {
                    ShapeFindings::gap(GapCause::UnresolvedName, &format!("{text}: {reason}"))
                }
                Some(Wrapped::Alias { shape }) => {
                    alias(text, (&qualified, shape), (surface, depth), seen)
                }
                Some(Wrapped::Class { .. }) if surface.premise => {
                    if surface.declared.contains(&qualified) {
                        dataclass_fields(text, &qualified, surface, seen)
                            .unwrap_or_else(|| ShapeFindings::gap(GapCause::FieldWalk, text))
                    } else {
                        undeclared_class(text, true)
                    }
                }
                Some(Wrapped::Class { .. }) => ShapeFindings::gap(
                    GapCause::FieldWalk,
                    &format!("{text}: the standard dataclass field model requires {NEEDS_PREMISE}"),
                ),
                _ => match blocked {
                    Some(blocked) => {
                        let (cause, detail) = GapCause::blocked(&qualified, blocked);
                        ShapeFindings::gap(cause, &format!("{text}: {detail}"))
                    }
                    None => ShapeFindings::gap(GapCause::UnresolvedName, text),
                },
            }
        }
    }
}

/// Read the alias body where it is written, at the depth of the name. The standard library names that the
/// body reads count under the premise, as in a signature. An alias that reaches itself is a gap.
fn alias(
    text: &str,
    (name, body): (&str, &TypeShape),
    (surface, depth): (&Surface<'_>, u32),
    seen: &mut Walk,
) -> ShapeFindings {
    seen.aliases += 1;
    if seen.aliases > ALIAS_BUDGET {
        return ShapeFindings::gap(
            GapCause::Alias,
            &format!("{text}: too many alias bodies to read"),
        );
    }
    let key = format!("alias {name}");
    if !seen.paths.insert(key.clone()) {
        return ShapeFindings::gap(
            GapCause::Alias,
            &format!("{text}: the alias reaches itself"),
        );
    }
    let mut found = ShapeFindings::default();
    for read in positions_of(surface.facts, &format!("{name}:alias"))
        .into_iter()
        .flatten()
    {
        let gate = standard(read, read, surface);
        found.assumed |= gate.assumed;
        if !Vec::is_empty(&gate.gaps) {
            seen.paths.remove(&key);
            return gate;
        }
    }
    found.merge(classify_shape(body, surface, depth, seen));
    seen.paths.remove(&key);
    found
}

/// The premise does not excuse a class that no component declares.
fn undeclared_class(text: &str, assumed: bool) -> ShapeFindings {
    ShapeFindings {
        leaves: vec![Leaf {
            text: text.to_owned(),
            why: "a class that no component declares".to_owned(),
            depth: 0,
            broad: false,
        }],
        gaps: Vec::new(),
        assumed,
    }
}

/// Walk only a complete field inventory from the collector's guarded dataclass model.
fn dataclass_fields(
    text: &str,
    target: &str,
    surface: &Surface<'_>,
    seen: &mut Walk,
) -> Option<ShapeFindings> {
    if !surface.premise {
        return None;
    }
    let Some(Wrapped::Class {
        init: Some(fields),
        attributes,
        ..
    }) = wrapped_of(surface.facts, target)
    else {
        return None;
    };
    // The current fact carries types only for generated __init__ parameters. If any class
    // attribute is absent from that inventory, do not assume it is not an instance field.
    let names: HashSet<&str> = fields.iter().map(|field| field.name.as_str()).collect();
    if attributes
        .iter()
        .any(|attribute| !names.contains(attribute.as_str()))
    {
        return None;
    }
    if !seen.paths.insert(target.to_owned()) {
        return Some(ShapeFindings::gap(
            GapCause::FieldWalk,
            &format!("{text}: recursive dataclass field walk"),
        ));
    }
    let mut found = ShapeFindings {
        assumed: true,
        ..ShapeFindings::default()
    };
    for field in fields {
        let field_text = format!("{target}.{}", field.name);
        let findings = if let Some(shape) = &field.shape {
            let key = format!("{target}.__init__:{}", field.name);
            let mut findings = classify_position_seen(shape, surface, &key, seen);
            for leaf in &mut findings.leaves {
                leaf.text = format!("{field_text}: {}", leaf.text);
                // A field leaf restarts its depth at 0 and an exception reads no `field_path`:
                // no exact exception of the position can cover it.
                leaf.broad = false;
            }
            for (_, detail) in &mut findings.gaps {
                *detail = format!("{field_text}: {detail}");
            }
            findings
        } else {
            ShapeFindings::gap(GapCause::MissingAnnotation, &field_text)
        };
        found.merge(findings);
    }
    seen.paths.remove(target);
    Some(found)
}

/// A name outside the scan: a type of the standard library that the collector names counts under
/// the premise `standard_library_unchanged` (AD-782); every other name is a type outside the scan.
pub(crate) fn standard(text: &str, qualified: &str, surface: &Surface<'_>) -> ShapeFindings {
    match standard_of(surface.facts, qualified) {
        None => ShapeFindings::gap(GapCause::ExternalType, text),
        Some(Standard::Changed(reason)) => ShapeFindings::gap(
            GapCause::ExternalType,
            &format!("{text}: the repository may change the standard library name {qualified} ({reason})"),
        ),
        Some(Standard::Type) if surface.premise => ShapeFindings {
            assumed: true,
            ..ShapeFindings::default()
        },
        Some(Standard::Type) => ShapeFindings::gap(
            GapCause::ExternalType,
            &format!("{text}: a type of the standard library; {NEEDS_PREMISE}"),
        ),
    }
}

#[cfg(test)]
#[path = "boundary_shapes_tests.rs"]
mod tests;
