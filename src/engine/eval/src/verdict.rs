// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The verdict of one rule and the decision that carries it (AD-363).
//!
use archkeel_model::Model;
#[cfg(test)]
use archkeel_model::Reason;

/// Evidence that eval found no hold for this rule in this model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ScopeComplete {
    serial: u64,
    rule: String,
}

impl ScopeComplete {
    pub(crate) fn for_rule(model: &Model, rule: &str) -> Self {
        Self {
            serial: model.serial(),
            rule: rule.to_owned(),
        }
    }

    /// True when this receipt belongs to the given model and rule.
    pub(crate) fn covers(&self, model: &Model, rule: &str) -> bool {
        self.serial == model.serial() && self.rule == rule
    }
}

/// The verdict of one rule. A caller reads it from a `Decision` by reference; it holds no bare
/// `Verdict`.
#[cfg(test)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    /// The rule holds, with the proof.
    Pass(ScopeComplete),
    /// The rule is broken.
    Fail,
    /// The facts do not decide the rule.
    Unknown,
}

/// A decided rule used in internal evaluator unit tests.
#[cfg(test)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Decision {
    verdict: Verdict,
    reason: Option<Reason>,
}

#[cfg(test)]
impl Decision {
    pub(crate) fn from_proof(proof: ScopeComplete) -> Self {
        Self {
            verdict: Verdict::Pass(proof),
            reason: None,
        }
    }

    /// True for a PASS of the rule `rule` of this model; false for any other decision.
    pub(crate) fn passes(&self, model: &Model, rule: &str) -> bool {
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
    pub(crate) fn verdict(&self) -> &Verdict {
        &self.verdict
    }

    /// The reason of an UNKNOWN.
    pub(crate) fn reason(&self) -> Option<&Reason> {
        self.reason.as_ref()
    }
}

/// The one home of two rules that the ruling of the report also checks (review M6, M9 of #1090).
#[cfg(test)]
#[path = "../tests/unit/verdict_tests.rs"]
mod tests;
