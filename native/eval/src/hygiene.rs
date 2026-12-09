// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Assess contract hygiene from declarations, model evidence and provenance text (AD-466).

use archkeel_contract::{Contract, Rule};
use archkeel_model::{ModelTree, TrojanHorseProblem};

use crate::{hygiene_pairs, hygiene_refs, interface_lifecycle};

/// The findings and coverage gaps of a root or mounted contract.
#[derive(Default)]
pub struct HygieneRows {
    /// Findings with their optional action.
    pub findings: Vec<(hygiene_refs::Finding, Option<&'static str>)>,
    /// Applicable checks for which no assessment is available.
    pub unread: Vec<(&'static str, &'static str)>,
}

impl HygieneRows {
    fn add(&mut self, findings: impl IntoIterator<Item = hygiene_refs::Finding>) {
        self.findings
            .extend(findings.into_iter().map(|finding| (finding, None)));
    }
}

/// Where the owner of a public entry comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owners {
    /// The packages and modules that the contract declares: every flat contract.
    Declared,
    /// The root model: a marker-6 directory contract owns by directory, which no declaration shows.
    Model,
}

/// The `reference.public_*` findings of the contract, with the owners that `owners` names.
fn public_rows(
    rows: &mut HygieneRows,
    (contract, tree): (&Contract, Option<&ModelTree>),
    owners: Owners,
) {
    match (owners, tree) {
        (Owners::Declared, _) => rows.add(hygiene_refs::public(contract.components())),
        (Owners::Model, Some(tree)) => {
            let modeled: Vec<archkeel_contract::Component> =
                tree.root().component_rows().cloned().collect();
            rows.add(hygiene_refs::public(&modeled));
        }
        (Owners::Model, _) => rows.unread.push((
            "reference",
            "reference.public_owner, reference.public_underscore",
        )),
    }
}

/// Known namespaces and SDK libraries for contract hygiene reference checks.
#[derive(Clone, Copy)]
pub struct HygieneScope<'a> {
    /// Observed project namespaces.
    pub namespaces: &'a [String],
    /// Standard or SDK library names outside project ownership.
    pub sdk: &'a [String],
}

/// Check the declared contract and any available scan or document evidence.
pub fn contract_hygiene(
    contract: &Contract,
    scope: HygieneScope<'_>,
    tree: Option<&ModelTree>,
    owners: Owners,
) -> HygieneRows {
    let mut rows = HygieneRows::default();
    rows.add(hygiene_refs::namespace(
        contract,
        scope.namespaces,
        scope.sdk,
    ));
    public_rows(&mut rows, (contract, tree), owners);
    rows.add(hygiene_refs::responsibility(contract));
    if contract
        .rules()
        .iter()
        .any(|rule| matches!(rule, Rule::InterfaceBoundary(_)))
    {
        if let Some(tree) = tree {
            rows.findings
                .extend(interface_lifecycle::interface_lifecycle(tree));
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
    let Some(tree) = tree else {
        return rows;
    };
    let model = tree.root();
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
