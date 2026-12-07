// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Assess contract hygiene from declarations, model evidence and provenance text (AD-466).

use archkeel_contract::{policy::InsideMount, Contract, Rule};
use archkeel_facts::reason::GapKind;
use archkeel_model::{ModelTree, TrojanHorseProblem};

use crate::{hygiene_graph, hygiene_pairs, hygiene_refs, interface_lifecycle};

/// The findings and coverage gaps of a root or mounted contract.
#[derive(Default)]
pub struct HygieneRows {
    /// Findings with their optional action.
    pub findings: Vec<(hygiene_refs::Finding, Option<&'static str>)>,
    /// Applicable checks for which no assessment is available.
    pub unread: Vec<(&'static str, &'static str)>,
    /// An informational summary of the component pairs that remain undecided.
    pub open: Option<String>,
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
    (contract, tree, index): (&Contract, Option<&ModelTree>, Option<usize>),
    owners: Owners,
) {
    match (owners, tree) {
        (Owners::Declared, _) => rows.add(hygiene_refs::public(contract.components())),
        (Owners::Model, Some(tree)) if index.is_none() => {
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

/// Check the declared contract and any available scan or document evidence.
pub fn contract_hygiene(
    contract: &Contract,
    (namespace, sdk): (&str, &[String]),
    tree: Option<&ModelTree>,
    owners: Owners,
    (mounts, index): (&[InsideMount], Option<usize>),
    documents: Option<&[(String, String)]>,
    compares_baseline: bool,
) -> HygieneRows {
    let mut rows = HygieneRows::default();
    rows.add(hygiene_refs::namespace(contract, namespace, sdk));
    public_rows(&mut rows, (contract, tree, index), owners);
    rows.add(hygiene_refs::responsibility(contract));
    if contract
        .rules()
        .iter()
        .any(|rule| matches!(rule, Rule::InterfaceBoundary(_)))
    {
        if let Some(tree) = tree {
            rows.findings
                .extend(interface_lifecycle::interface_lifecycle(
                    tree, mounts, index,
                ));
        } else {
            rows.unread.push((
                "interface",
                "interface.undeclared, interface.unused, interface.usage_unknown, \
                interface.missing, interface.planned_built",
            ));
        }
    }
    if index.is_some() {
        rows.add(
            contract
                .declarations()
                .iter()
                .flat_map(|d| d.trojan_horse_reach())
                .enumerate()
                .map(|(index, declaration)| {
                    (
                GapKind::TrojanHorseReachInside,
                format!("/declarations/trojan_horse_reach/{index}"),
                declaration.id().as_text().to_owned(),
                "an inside contract cannot declare the reach of a trojan horse; declare it in the \
                 root contract; the declaration is not applied".to_owned(),
            )
                }),
        );
        return rows;
    }
    rows.add(hygiene_refs::rationale(contract));
    if let Some(declarations) = contract.declarations() {
        if !declarations.compat().is_empty() {
            rows.unread.push(("compatibility", "compatibility.invalid"));
        }
        if !declarations.measurement_budgets().is_empty() && !compares_baseline {
            rows.add([(
                GapKind::BudgetUnknown,
                "/declarations/measurement_budgets".to_owned(),
                "measurement_budgets".to_owned(),
                "the contract declares measurement budgets and this run compares them with no \
                 baseline file: run with --baseline FILE"
                    .to_owned(),
            )]);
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
    rows.add(hygiene_refs::unscanned(contract, graph));
    rows.add(hygiene_refs::api_surface(contract, graph));
    let observed = hygiene_pairs::observed(model);
    let (open, findings) = hygiene_pairs::closed_world(contract, &observed);
    rows.open = open;
    rows.add(
        findings
            .into_iter()
            .map(|(code, subject, claim)| (code, "/rules".to_owned(), subject, claim)),
    );
    if let Some(documents) = documents {
        let unconfirmed = hygiene_pairs::unconfirmed(model, &observed);
        let declared = hygiene_pairs::declared_grants(contract);
        let incomplete =
            graph.observed().analysis().written_sites_required && !model.has_written_coverage();
        rows.add(
            hygiene_graph::findings(documents, (&observed, &unconfirmed), &declared, incomplete)
                .into_iter()
                .map(|(code, subject, claim)| (code, "/components".to_owned(), subject, claim)),
        );
    }
    rows
}
