// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Findings for a declared type and the shape measured at its binding.

use archkeel_contract::DeclaredType;
use archkeel_facts::type_shape::TypeShape;

pub(crate) use crate::annotation_core::short_name;
use crate::annotation_core::Compared;
use crate::type_names::Names;

/// A declared signature that differs from the measured one, at one place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MismatchedSignature {
    /// The stable id of this violation.
    pub id: String,
    /// The rule that the signature breaks.
    pub rule: String,
    /// The component that declares the operation.
    pub component: String,
    /// The declared operation.
    pub operation: String,
    /// The component-relative path of the declaration that differs.
    pub declaration: String,
    /// The declared binding of the operation, e.g. `billing.api:charge`, when present.
    pub binding: Option<String>,
    /// The place of the difference: a parameter, `parameters`, `return` or `async`.
    pub place: String,
    /// The declared form, as text.
    pub declared: String,
    /// The measured form, as written.
    pub observed: String,
    /// The evidence of the measured entity.
    pub evidence: Vec<String>,
}

/// The declared type as text, for a finding.
pub(crate) fn text(declared: &DeclaredType) -> String {
    match declared {
        DeclaredType::Name(name) => name.clone(),
        DeclaredType::Optional(inner) => format!("optional<{}>", text(inner)),
        DeclaredType::List(inner) => format!("list<{}>", text(inner)),
        DeclaredType::Set(inner) => format!("set<{}>", text(inner)),
        DeclaredType::Map(key, value) => format!("map<{}, {}>", text(key), text(value)),
        DeclaredType::Result(ok, error) => format!("result<{}, {}>", text(ok), text(error)),
        DeclaredType::Tuple(items) => {
            let inner: Vec<String> = items.iter().map(text).collect();
            format!("tuple<{}>", inner.join(", "))
        }
    }
}

#[derive(Default)]
pub(super) struct Found {
    pub(super) differences: Vec<(String, String, String)>,
    pub(super) unmeasured: Vec<String>,
    pub(super) additional_evidence: Vec<String>,
}

impl Found {
    pub(super) fn differ(&mut self, place: &str, declared: String, observed: &str) {
        self.differences
            .push((place.to_owned(), declared, observed.to_owned()));
    }
}

pub(super) fn annotation_of(
    names: &Names<'_>,
    place: &str,
    declared: &DeclaredType,
    written: Option<&str>,
    shape: Option<&TypeShape>,
    found: &mut Found,
) {
    let Some(shape) = shape else {
        found
            .unmeasured
            .push(format!("annotation shape missing: {place}"));
        return;
    };
    if matches!(shape, TypeShape::Unannotated {}) {
        let label = place.strip_prefix("parameter ").unwrap_or(place);
        found
            .unmeasured
            .push(format!("annotation missing: {label}"));
        return;
    }
    let annotation = written.unwrap_or_else(|| shape.text());
    match shape::compare(declared, shape, names) {
        Compared::Same => {}
        Compared::Differ => found.differ(place, text(declared), annotation),
        Compared::Unmapped => found.unmeasured.push(format!(
            "annotation form not mapped: {place} `{annotation}`"
        )),
        Compared::Unproven(cause) => found.unmeasured.push(format!(
            "type identity not proven: {place} `{annotation}`: {cause}"
        )),
    }
}

#[path = "signature_shape.rs"]
mod shape;

#[cfg(test)]
#[path = "../tests/unit/signature_annotation_tests.rs"]
mod tests;
