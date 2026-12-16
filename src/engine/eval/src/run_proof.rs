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
use archkeel_model::{Model, Reason};

use crate::decide::RuleResult;

/// A PASS of a whole run. It names the serial of each model whose run proof it holds.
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
pub(crate) fn run_proof<'r>(
    model: &Model,
    results: impl IntoIterator<Item = &'r RuleResult>,
) -> Result<RunPass, RunGap> {
    crate::scope_order::run(model).map_err(RunGap::Scope)?;
    pass_run(model, results)
}

pub(crate) fn pass_run<'r>(
    model: &Model,
    results: impl IntoIterator<Item = &'r RuleResult>,
) -> Result<RunPass, RunGap> {
    let items: Vec<_> = results.into_iter().collect();
    let rules: Vec<_> = crate::selection::binding_rules(model, crate::construct_match::covers)
        .map(|r| head_of(r).id().as_text())
        .collect();
    let ids = || rules.iter().copied();
    if let Some(index) = items
        .iter()
        .position(|item| !ids().any(|id| item.passes(model, id)))
    {
        return Err(RunGap::NotPass(index));
    }
    if let Some(id) = ids().find(|id| !items.iter().any(|item| item.passes(model, id))) {
        return Err(RunGap::Rule(id.to_owned()));
    }
    Ok(RunPass {
        serials: vec![model.serial()],
    })
}
