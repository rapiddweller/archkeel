// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The premises of a PASS: what the contract states and the facts do not prove (AD-664, AD-764).
//!
//! A premise is a claim of the contract, not a proof. A rule that passes and rests on an approved
//! window is a CONDITIONAL PASS (AD-2260 rule 9): the frame names each premise of the rule once, in
//! `premises`. `trojan_horse_reach` holds the applied declarations as evidence of those premises.
//! Eval supplies the premises of each rule.

use std::collections::BTreeMap;

use archkeel_eval::RulePremise;
use archkeel_model::{Applied, Model, PremiseKind};
use serde::Serialize;

/// The independent decision for the subject of an external user premise.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ::schemars::JsonSchema)]
pub(super) struct ExternalReview {
    pub(super) digest: String,
    revision: String,
    pub(super) approved_by: String,
}

/// One premise of a PASS rule as the frame writes it: its kind word and its subject.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ::schemars::JsonSchema)]
pub(crate) struct Premise {
    /// `trojan_horse_reach`, `external_user`, or the name of a declared premise (AD-764).
    pub(super) kind: String,
    /// The site, the item or the scope that the premise covers.
    pub(super) subject: String,
    /// The roles and premise ID of an approved window.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) approval: Option<archkeel_eval::WindowDecision>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) external_review: Option<ExternalReview>,
}

impl Premise {
    pub(super) fn of(premise: &RulePremise) -> Self {
        match premise {
            RulePremise::ExternalUser {
                symbol,
                digest,
                revision,
                approved_by,
            } => Self {
                kind: archkeel_model::kind_word(PremiseKind::ExternalUser).to_owned(),
                subject: symbol.clone(),
                external_review: Some(ExternalReview {
                    digest: digest.clone(),
                    revision: revision.clone(),
                    approved_by: approved_by.clone(),
                }),
                approval: None,
            },
            RulePremise::ExactSource(owner) => Self {
                kind: "exact_source".to_owned(),
                subject: owner.clone(),
                external_review: None,
                approval: None,
            },
            RulePremise::Approved(approval) => Self {
                kind: archkeel_model::kind_word(PremiseKind::ApprovedWindow).to_owned(),
                subject: approval.premise_id.clone(),
                approval: Some(approval.clone()),
                external_review: None,
            },
        }
    }
}

/// A note of the run: a fact that the reader must see and that changes no verdict (AD-1054).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ::schemars::JsonSchema)]
pub(crate) struct Note {
    /// The stable code of the note.
    code: &'static str,
    /// The note in words.
    text: String,
}

/// The premises of a run as the frame writes them. The first two keys are the keys of AD-664.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, ::schemars::JsonSchema)]
pub(crate) struct Premises {
    /// The notes of the run: facts that change no verdict (AD-1054).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    notes: Vec<Note>,
    /// Each applied declaration of a trojan horse reach of the run (AD-664).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    trojan_horse_reach: Vec<TrojanHorseRow>,
    /// Each FAIL rule whose every violation rests on an edge that a declaration only allows, with
    /// the ids of the declarations (AD-1052): the rule says "FAIL from a declared reach".
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    fail_from_declared_reach: BTreeMap<String, Vec<String>>,
    /// Each PASS rule that rests on a premise of the contract, with each premise (AD-764): never
    /// a plain PASS.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    premises: BTreeMap<String, Vec<Premise>>,
}

impl Premises {
    /// The premises of each PASS rule.
    pub(crate) fn by_rule(&self) -> &BTreeMap<String, Vec<Premise>> {
        &self.premises
    }

    /// Each FAIL rule that rests on a declared reach only, with the declaration ids.
    pub(crate) fn fail_from_declared_reach(&self) -> &BTreeMap<String, Vec<String>> {
        &self.fail_from_declared_reach
    }

    /// The premises of the PASS rules and the applied trojan horse declarations of the run.
    pub(crate) fn of(
        premises: BTreeMap<String, Vec<Premise>>,
        model: Option<&Model>,
        fail_from_declared_reach: BTreeMap<String, Vec<String>>,
        findings: BTreeMap<&'static str, String>,
    ) -> Self {
        let trojan_horse_reach = once(model.map(rows).unwrap_or_default());
        let notes: Vec<Note> = findings
            .into_iter()
            .map(|(code, text)| Note { code, text })
            .collect();
        Premises {
            notes,
            trojan_horse_reach,
            fail_from_declared_reach,
            premises,
        }
    }
}

/// One applied declaration as the frame writes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ::schemars::JsonSchema)]
pub(crate) struct TrojanHorseRow {
    /// The id of the declaration.
    id: String,
    /// Why the reach holds, as the declaration words it.
    rationale: String,
    /// The module of the trojan horse.
    module: String,
    /// The line of the trojan horse site.
    line: u32,
    /// The form of the trojan horse.
    trojan_horse: String,
    /// The declared module prefixes that the trojan horse may import.
    loads: Vec<String>,
    /// The scanned targets of the possible dependency edges, not observed imports.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    possible_loads: Vec<String>,
    /// The modules that can reach the bound name and that `covers` names (AD-1056).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    covered: Vec<String>,
    /// The number of modules in `covered`: the modules that the contract trusts not to hand the
    /// bound name to an uncovered module (AD-1056). Absent without covered modules.
    #[serde(default, skip_serializing_if = "is_zero")]
    covered_count: usize,
    /// The declared module prefixes whose names the trojan horse may change.
    changes: Vec<String>,
    /// The site runs user input under the premise `user_code_outside_product` (#2239).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    user_code: bool,
}

/// True for a count of zero, which the frame leaves out.
fn is_zero(count: &usize) -> bool {
    *count == 0
}

/// The applied declarations of the run, in contract order.
fn rows(model: &Model) -> Vec<TrojanHorseRow> {
    model
        .graph()
        .trojan_horses()
        .applied()
        .iter()
        .map(row)
        .collect()
}

/// One row for each declaration: a declaration with a `count` applies to several trojan horses.
fn once(all: Vec<TrojanHorseRow>) -> Vec<TrojanHorseRow> {
    let mut rows: Vec<TrojanHorseRow> = Vec::new();
    for next in all {
        if !rows.iter().any(|kept| kept.id == next.id) {
            rows.push(next);
        }
    }
    rows
}

/// The row of one applied declaration.
fn row(trojan_horse: &Applied) -> TrojanHorseRow {
    TrojanHorseRow {
        id: trojan_horse.id.clone(),
        rationale: trojan_horse.rationale.clone(),
        module: trojan_horse.module.clone(),
        line: trojan_horse.line,
        trojan_horse: trojan_horse.trojan_horse().to_owned(),
        loads: trojan_horse.loads.clone(),
        possible_loads: trojan_horse
            .edges
            .iter()
            .map(|(target, _)| target.clone())
            .collect(),
        covered: trojan_horse.covered.clone(),
        covered_count: trojan_horse.covered.len(),
        changes: trojan_horse.changes.clone(),
        user_code: trojan_horse.user_code,
    }
}
