// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Assess contract hygiene from declarations, model evidence and provenance text (AD-466).

use std::collections::BTreeSet;

use archkeel_contract::{Contract, DeclaredTypeKind, Hold, Rule, SIGNATURE_CAPABILITY};
use archkeel_model::{Model, TrojanHorseProblem};

use crate::lifecycle_conformity::{self, Lifecycle};
use crate::{hygiene_pairs, hygiene_refs, interface_lifecycle};

/// The findings and coverage gaps of a root or mounted contract.
#[derive(Default)]
pub struct HygieneRows {
    /// Findings with their optional action and the directory of a child node.
    pub findings: Vec<(hygiene_refs::LocatedFinding, Option<&'static str>)>,
    /// Optional publications with no proven consumer in structural mode.
    pub observations: Vec<String>,
    /// Applicable checks for which no assessment is available.
    pub unread: Vec<(&'static str, &'static str)>,
}

impl HygieneRows {
    fn add(&mut self, findings: impl IntoIterator<Item = hygiene_refs::Finding>) {
        self.findings
            .extend(findings.into_iter().map(|finding| ((None, finding), None)));
    }
}

/// Where the owner of a public entry comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owners {
    /// The packages and modules that the contract declares: every flat contract.
    Declared,
    /// The model: a marker-6 directory contract owns by directory, which no declaration shows.
    Model,
}

/// The `reference.public_*` findings of the contract, with the owners that `owners` names.
fn public_rows(
    rows: &mut HygieneRows,
    (contract, model): (&Contract, Option<&Model>),
    owners: Owners,
) {
    match (owners, model) {
        (Owners::Declared, _) => rows.add(hygiene_refs::public(contract.components(), model)),
        (Owners::Model, Some(model)) => {
            let modeled: Vec<archkeel_contract::Component> =
                model.component_rows().cloned().collect();
            rows.add(hygiene_refs::public(&modeled, Some(model)));
        }
        (Owners::Model, _) => rows.unread.push((
            "reference",
            "reference.public_owner, reference.public_underscore",
        )),
    }
}

/// Unretired marker-6 capability holds: active rules retire only the fields that Eval checks.
fn unretired_capabilities(
    contract: &Contract,
    holds: &[Hold],
    lifecycle: &Lifecycle,
    measured: bool,
) -> BTreeSet<&'static str> {
    let sig_covered = contract.declares_conformity();
    let req_covered = crate::selection::binding_written(contract)
        .any(|rule| matches!(rule, Rule::CompleteRequires(_)));
    let signed = |hold: &Hold| {
        contract
            .signatures()
            .iter()
            .any(|s| s.component == hold.component && s.declaration == hold.item)
    };
    let types = contract.declared_types();
    let constants = contract.declared_constants();
    let retired = |hold: &Hold| match hold.field {
        "Operation.signature" | "Operation.async" => {
            (sig_covered || measured) && hold.capability == SIGNATURE_CAPABILITY && signed(hold)
        }
        // SM15 is enforced for bound opaque receivers by complete_requires.
        "DataType.kind" => {
            crate::selection::static_structure(contract)
                && measured
                && req_covered
                && types.iter().any(|t| {
                    t.component == hold.component
                        && t.name == hold.item
                        && t.lifecycle.is_none()
                        && t.kind == DeclaredTypeKind::Opaque
                        && t.binding.is_some()
                })
        }
        "DataType.fields" => {
            (sig_covered || measured)
                && types.iter().any(|t| {
                    t.component == hold.component
                        && t.name == hold.item
                        && t.lifecycle.is_none()
                        && matches!(
                            t.kind,
                            DeclaredTypeKind::Record | DeclaredTypeKind::SelectedRecord
                        )
                        && t.fields.iter().all(|f| !f.omittable)
                })
        }
        "DataType.values" => {
            (sig_covered || measured)
                && types.iter().any(|t| {
                    t.component == hold.component
                        && t.name == hold.item
                        && t.lifecycle.is_none()
                        && t.kind == DeclaredTypeKind::Enumeration
                        && t.variants
                            .iter()
                            .all(|v| v.fields.iter().all(|f| !f.omittable))
                })
        }
        "DataType.methods" => {
            (measured || (sig_covered && signed(hold)))
                && types.iter().any(|t| {
                    t.component == hold.component && t.declares_method(&hold.item).is_some()
                })
        }
        "Constant.type" => {
            (sig_covered || measured)
                && constants.iter().any(|c| {
                    c.component == hold.component && c.name == hold.item && c.lifecycle.is_none()
                })
        }
        "Grant.obligation" | "Grant.uses" | "Interface.uses" => req_covered,
        "DataType.lifecycle" | "Constant.lifecycle" => {
            lifecycle
                .decided
                .contains(&(hold.component.clone(), hold.item.clone(), hold.field))
        }
        // `Operation.errors` and `S4 layout` remain held.
        _ => false,
    };
    holds
        .iter()
        .filter(|hold| !retired(hold))
        .map(|hold| hold.capability)
        .collect()
}

/// Check the declared contract and any available scan or document evidence.
pub fn contract_hygiene(
    contract: &Contract,
    namespaces: &[String],
    sdk: &[String],
    model: Option<&Model>,
    owners: Owners,
    holds: &[Hold],
) -> HygieneRows {
    let mut rows = HygieneRows::default();
    rows.add(hygiene_refs::namespace(contract, namespaces, sdk));
    rows.findings.extend(
        hygiene_refs::external_types(contract, namespaces, model)
            .into_iter()
            .map(|located| (located, None)),
    );
    public_rows(&mut rows, (contract, model), owners);
    rows.add(hygiene_refs::responsibility(contract));
    if crate::selection::binding_written(contract)
        .any(|rule| matches!(rule, Rule::InterfaceBoundary(_)))
    {
        if let Some(model) = model {
            for (finding, action) in
                interface_lifecycle::interface_lifecycle(model, &mut rows.observations)
            {
                rows.findings.push(((None, finding), action));
            }
        } else {
            rows.unread.push((
                "interface",
                "interface.undeclared, interface.unused, interface.usage_unknown, \
                interface.missing, interface.planned_built",
            ));
        }
    }
    rows.add(hygiene_refs::rationale(contract));
    if let Some(declarations) = contract.declarations() {
        if !declarations.compat().is_empty() {
            rows.unread.push(("compatibility", "compatibility.invalid"));
        }
    }
    let lifecycle = lifecycle_conformity::check(contract, model);
    rows.add(lifecycle.findings.iter().cloned());
    for capability in unretired_capabilities(contract, holds, &lifecycle, model.is_some()) {
        rows.unread.push((capability, capability));
    }
    let Some(model) = model else {
        return rows;
    };
    let graph = model.graph();
    rows.add(
        graph
            .trojan_horses()
            .problems()
            .iter()
            .map(|(index, id, problem)| {
                let problem: &TrojanHorseProblem = problem;
                (
                    problem.code(),
                    format!("/declarations/trojan_horse_reach/{index}"),
                    id.clone(),
                    problem.text(),
                )
            }),
    );
    rows.add(hygiene_refs::unscanned(model));
    rows.add(hygiene_refs::api_surface(contract, graph));
    rows.add(
        hygiene_pairs::closed_world(model)
            .into_iter()
            .map(|(code, subject, claim)| (code, "/rules".to_owned(), subject, claim)),
    );
    rows
}
