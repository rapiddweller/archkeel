// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The S6 lifecycle check of contract hygiene for declared types and constants.
//!
//! A `planned` declaration states that the item is not built yet. The check uses only the declared
//! bindings and the declared type names. It never infers a binding or a type.
//!
//! - Invalid progression: a planned declaration has an explicit binding and the scan observes the
//!   item. The finding is `lifecycle.planned_built`.
//! - Invalid reference: a built declaration names a planned type of the contract. The finding is
//!   `lifecycle.planned_referenced`.
//! - A planned declaration with no binding has nothing to observe, so the check decides it from the
//!   contract alone.
//! - A binding with incomplete evidence (no symbol table, or no complete coverage of its module)
//!   is not decided. Its hold stays, so the verdict is UNKNOWN and never PASS.

use std::collections::{BTreeSet, HashSet};

use archkeel_contract::{Contract, DeclaredType};
use archkeel_facts::reason::GapKind;
use archkeel_model::{Model, SignatureRelation};

use crate::hygiene_refs::Finding;

/// The findings and the lifecycle holds that the check decided: `(component, item, field)`.
#[derive(Default)]
pub(crate) struct Lifecycle {
    pub(crate) findings: Vec<Finding>,
    pub(crate) decided: BTreeSet<(String, String, &'static str)>,
}

pub(crate) fn check(contract: &Contract, model: Option<&Model>) -> Lifecycle {
    let mut out = Lifecycle::default();
    let types = contract.declared_types();
    let constants = contract.declared_constants();
    let planned: HashSet<(&str, &str)> = types
        .iter()
        .filter(|spec| spec.lifecycle.is_some())
        .map(|spec| (spec.component.as_str(), spec.name.as_str()))
        .collect();

    for spec in types.iter().filter(|spec| spec.lifecycle.is_some()) {
        progression(
            &mut out,
            model,
            (&spec.component, &spec.name, "DataType.lifecycle"),
            spec.binding.as_deref(),
        );
    }
    for constant in constants.iter().filter(|c| c.lifecycle.is_some()) {
        progression(
            &mut out,
            model,
            (&constant.component, &constant.name, "Constant.lifecycle"),
            constant.binding.as_deref(),
        );
    }

    let mut reference = |component: &str, item: &str, ty: &DeclaredType| {
        for (owner, name) in planned_names(component, ty, &planned) {
            out.findings.push((
                GapKind::LifecyclePlannedReferenced,
                "/declarations".to_owned(),
                format!("{component}.{item}"),
                format!("The built declaration names the planned type {owner}.{name}."),
            ));
        }
    };
    for spec in types.iter().filter(|spec| spec.lifecycle.is_none()) {
        let fields = spec
            .fields
            .iter()
            .chain(spec.variants.iter().flat_map(|variant| &variant.fields));
        for field in fields {
            reference(&spec.component, &spec.name, &field.ty);
        }
    }
    for constant in constants.iter().filter(|c| c.lifecycle.is_none()) {
        reference(&constant.component, &constant.name, &constant.ty);
    }
    for signature in contract.signatures() {
        let parameters = signature.parameters.iter().map(|parameter| &parameter.ty);
        for ty in parameters.chain([&signature.returns]) {
            reference(&signature.component, &signature.operation, ty);
        }
    }
    out
}

fn progression(
    out: &mut Lifecycle,
    model: Option<&Model>,
    (component, item, field): (&str, &str, &'static str),
    binding: Option<&str>,
) {
    let decided = match (binding, model) {
        (None, _) => true,
        (Some(_), None) => false,
        (Some(binding), Some(model)) => match model.related_declaration(Some(binding)) {
            SignatureRelation::NoObserved {
                complete_coverage, ..
            } => complete_coverage,
            SignatureRelation::BindingMissing | SignatureRelation::NoSymbolTable => false,
            SignatureRelation::Ambiguous(_)
            | SignatureRelation::ObservedIncomplete(_)
            | SignatureRelation::Matched(_) => {
                out.findings.push((
                    GapKind::LifecyclePlannedBuilt,
                    "/declarations".to_owned(),
                    format!("{component}.{item}"),
                    format!("The planned declaration is built: the scan observes {binding}."),
                ));
                true
            }
        },
    };
    if decided {
        out.decided
            .insert((component.to_owned(), item.to_owned(), field));
    }
}

/// The planned `(component, name)` pairs that `ty` names. `Name` is local, `component.Name` is not.
fn planned_names<'a>(
    component: &'a str,
    ty: &'a DeclaredType,
    planned: &HashSet<(&str, &str)>,
) -> Vec<(&'a str, &'a str)> {
    match ty {
        DeclaredType::Name(text) => {
            let pair = text.split_once('.').unwrap_or((component, text));
            planned
                .contains(&pair)
                .then_some(pair)
                .into_iter()
                .collect()
        }
        DeclaredType::Optional(inner) | DeclaredType::List(inner) => {
            planned_names(component, inner, planned)
        }
        DeclaredType::Map(first, second) | DeclaredType::Result(first, second) => {
            let mut found = planned_names(component, first, planned);
            found.extend(planned_names(component, second, planned));
            found
        }
        DeclaredType::Tuple(items) => items
            .iter()
            .flat_map(|item| planned_names(component, item, planned))
            .collect(),
    }
}
