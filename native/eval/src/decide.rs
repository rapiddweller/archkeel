// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The status fold of one rule.
//!
//! Reference engine: `ir/decisions.py` `_rule_status` and `rule_assessments`. The order is its
//! order: violations give FAIL (a violation is a fact also in an incomplete scope); else the
//! evaluator reads the coverage receipt (`Model::prove_scope`, AD-378): an incomplete observation, a
//! rule without a receipt and a rule with an undecided position give UNKNOWN with the reason;
//! a complete scope gives PASS.

use archkeel_contract::Rule;
use archkeel_model::Model;

use crate::verdict::{Decision, Verdict};
use crate::violation::Violation;

/// The result of a rule, a part or a system, ordered by strength of finding.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Conformity {
    /// Conformity is proven in the checked scope.
    Pass,
    /// Conformity holds under an approved window.
    ConditionalPass,
    /// The evidence is not enough for a verdict.
    Unknown,
    /// A violation is proven.
    Fail,
}

impl Conformity {
    /// A rule verdict qualified by the number of approved windows.
    pub fn of(verdict: &Verdict, premises: usize) -> Self {
        match verdict {
            Verdict::Fail => Self::Fail,
            Verdict::Unknown => Self::Unknown,
            Verdict::Pass(_) => Self::passing(premises),
        }
    }

    /// A passing rule qualified by the number of approved windows.
    pub fn passing(premises: usize) -> Self {
        if premises == 0 {
            Self::Pass
        } else {
            Self::ConditionalPass
        }
    }

    /// Aggregate the results in the fixed order of AD-2260 rule 9.
    pub fn fold(parts: impl IntoIterator<Item = Self>) -> Self {
        parts.into_iter().max().unwrap_or(Self::Pass)
    }
}

/// The decision of a rule with these violations.
pub(crate) fn decide(model: &Model, rule: &Rule, violations: &[Violation]) -> Decision {
    if !violations.is_empty() {
        return Decision::fail();
    }
    Decision::from_scope(model.prove_scope(rule))
}
