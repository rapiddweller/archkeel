// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The proof that a whole run passes (lead decision L-35b, AD-378, AD-381).
//!
//! A run can pass when each scope is complete and each rule has a PASS of its own model.

#![deny(
    clippy::wildcard_enum_match_arm,
    clippy::match_wildcard_for_single_variants
)]

use archkeel_contract::head_of;
use archkeel_model::{Model, ModelTree, Reason};

use crate::verdict::Decision;

/// A PASS of a whole run. It names the serial of each model whose run proof it holds: one model,
/// or each model of a tree in the order of the tree (AD-385).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunPass {
    serials: Vec<u64>,
}

impl RunPass {
    /// True when this PASS comes from the run proof of `model` alone.
    pub fn of(&self, model: &Model) -> bool {
        self.serials == [model.serial()]
    }
}

/// Why a run has no run proof.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunGap {
    /// The scope of the model is not complete (`Model::run_coverage`).
    Scope(Reason),
    /// A rule of the contract has no PASS of this model: the rule id.
    Rule(String),
    /// The decision at this index is not a PASS of a rule of this contract and model.
    NotPass(usize),
}

#[cfg(test)]
pub(crate) fn run_proof(model: &Model, decisions: &[&Decision]) -> Result<u64, RunGap> {
    crate::scope_order::run(model).map_err(RunGap::Scope)?;
    rule_proof(model, decisions)
}

fn rule_proof(model: &Model, decisions: &[&Decision]) -> Result<u64, RunGap> {
    let ids = || {
        model
            .contract()
            .rules()
            .iter()
            .map(|r| head_of(r).id().as_text())
    };
    if let Some(index) = decisions
        .iter()
        .position(|d| !ids().any(|id| d.passes(model, id)))
    {
        return Err(RunGap::NotPass(index));
    }
    if let Some(id) = ids().find(|id| !decisions.iter().any(|d| d.passes(model, id))) {
        return Err(RunGap::Rule(id.to_owned()));
    }
    Ok(model.serial())
}

pub(crate) fn pass_run<'d>(
    tree: &ModelTree,
    decisions: impl IntoIterator<Item = &'d Decision>,
) -> Result<RunPass, RunGap> {
    let models: Vec<&Model> = tree.models().collect();
    let mut shares: Vec<Vec<&Decision>> = vec![Vec::new(); models.len()];
    for (index, decision) in decisions.into_iter().enumerate() {
        let owner = models.iter().position(|model| {
            model
                .contract()
                .rules()
                .iter()
                .any(|rule| decision.passes(model, head_of(rule).id().as_text()))
        });
        match owner.and_then(|owner| shares.get_mut(owner)) {
            Some(share) => share.push(decision),
            None => return Err(RunGap::NotPass(index)),
        }
    }
    let serials = models
        .into_iter()
        .zip(shares)
        .map(|(model, share)| rule_proof(model, &share))
        .collect::<Result<_, _>>()?;
    Ok(RunPass { serials })
}
