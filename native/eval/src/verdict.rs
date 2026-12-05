// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The verdict of one rule and the decision that carries it (AD-363).
//!
use archkeel_model::{Model, Reason};

/// Evidence that eval found no hold for this rule in this model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScopeComplete {
    serial: u64,
    rule: String,
}

impl ScopeComplete {
    /// True when this receipt belongs to the given model and rule.
    pub fn covers(&self, model: &Model, rule: &str) -> bool {
        self.serial == model.serial() && self.rule == rule
    }
}

/// The verdict of one rule. A caller reads it from a `Decision` by reference; it holds no bare
/// `Verdict`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The rule holds, with the proof.
    Pass(ScopeComplete),
    /// The rule is broken.
    Fail,
    /// The facts do not decide the rule.
    Unknown,
}

/// A decided rule. The fields are private. A PASS names
/// the rule of its proof and the serial of its model: a caller checks both
/// (`Decision::passes`), because a type cannot stop a value of one model or rule from moving
/// to another (AD-378).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decision {
    verdict: Verdict,
    reason: Option<Reason>,
}

impl Decision {
    pub(crate) fn pass(model: &Model, rule: &str) -> Self {
        Self {
            verdict: Verdict::Pass(ScopeComplete {
                serial: model.serial(),
                rule: rule.to_owned(),
            }),
            reason: None,
        }
    }

    /// True for a PASS of the rule `rule` of this model; false for any other decision.
    pub fn passes(&self, model: &Model, rule: &str) -> bool {
        matches!(&self.verdict, Verdict::Pass(receipt) if receipt.covers(model, rule))
    }

    /// FAIL: a found violation is a fact also in an incomplete scope.
    pub(crate) fn fail() -> Decision {
        Decision {
            verdict: Verdict::Fail,
            reason: None,
        }
    }

    /// UNKNOWN, with its reason.
    pub(crate) fn unknown(reason: Reason) -> Decision {
        Decision {
            verdict: Verdict::Unknown,
            reason: Some(reason),
        }
    }

    /// The verdict.
    pub fn verdict(&self) -> &Verdict {
        &self.verdict
    }

    /// The reason of an UNKNOWN.
    pub fn reason(&self) -> Option<&Reason> {
        self.reason.as_ref()
    }
}

/// The one home of two rules that the ruling of the report also checks (review M6, M9 of #1090).
#[cfg(test)]
#[path = "verdict_tests.rs"]
mod tests;
