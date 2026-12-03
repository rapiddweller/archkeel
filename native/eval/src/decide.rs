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

use archkeel_contract::{head_of, kind_of, Rule, RuleKind};
use archkeel_model::{Cause, Model, Part, Reason, UsedPremise, WindowDecision};

use crate::verdict::{Decision, Verdict};
use crate::violation::Violation;

/// The result of a rule, a part or a system, ordered by strength of finding.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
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

impl From<&Verdict> for Conformity {
    fn from(verdict: &Verdict) -> Self {
        match verdict {
            Verdict::Fail => Self::Fail,
            Verdict::Unknown => Self::Unknown,
            Verdict::Pass(_) => Self::Pass,
        }
    }
}

impl Conformity {
    /// The verdict as a person reads it.
    pub fn label(self) -> &'static str {
        match self {
            Self::Pass => "PASS",
            Self::ConditionalPass => "CONDITIONAL PASS",
            Self::Unknown => "UNKNOWN",
            Self::Fail => "FAIL",
        }
    }

    pub(crate) fn under_approval(self) -> Self {
        match self {
            Self::Pass => Self::ConditionalPass,
            Self::ConditionalPass | Self::Unknown | Self::Fail => self,
        }
    }

    /// Aggregate the results in the fixed order of AD-2260 rule 9.
    pub fn fold(parts: impl IntoIterator<Item = Self>) -> Self {
        parts.into_iter().max().unwrap_or(Self::Pass)
    }
}

/// The verdict of a frame row and the evidence it cites.
pub struct RuleResult {
    conformity: Conformity,
    premises: Vec<RulePremise>,
    windows: Vec<String>,
}

/// Evidence for the premises of a passing rule.
pub enum RulePremise {
    /// A declaration that the model applied.
    Declared(UsedPremise),
    /// A window approved in the contract.
    Approved(WindowDecision),
}

impl RuleResult {
    pub(crate) fn new(conformity: Conformity) -> Self {
        Self {
            conformity,
            premises: Vec::new(),
            windows: Vec::new(),
        }
    }

    pub(crate) fn linked(mut self, model: &Model, ids: Vec<String>) -> (Self, Option<Reason>) {
        for id in ids {
            match model
                .graph()
                .windows()
                .get(&id)
                .and_then(|w| w.approval.as_ref())
            {
                Some(approval) => self.approve(approval),
                None => self.windows.push(id),
            }
        }
        let hold = if self.holds() && !self.windows.is_empty() {
            self.conformity = Conformity::Unknown;
            self.premises.clear();
            Some(Cause::Receipt("an unapproved window can change what the rule reads").into())
        } else {
            None
        };
        (self, hold)
    }

    pub(crate) fn approved<'a>(
        mut self,
        approvals: impl IntoIterator<Item = &'a WindowDecision>,
    ) -> Self {
        for approval in approvals {
            self.approve(approval);
        }
        self
    }

    pub(crate) fn with_declared(mut self, collect: impl FnOnce() -> Vec<UsedPremise>) -> Self {
        if self.holds() {
            self.premises
                .extend(collect().into_iter().map(RulePremise::Declared));
        }
        self
    }

    fn approve(&mut self, approval: &WindowDecision) {
        if self.holds()
            && !self
                .premises
                .iter()
                .any(|entry| matches!(entry, RulePremise::Approved(prior) if prior == approval))
        {
            self.premises.push(RulePremise::Approved(approval.clone()));
            self.conformity = self.conformity.under_approval();
        }
    }

    fn holds(&self) -> bool {
        matches!(
            self.conformity,
            Conformity::Pass | Conformity::ConditionalPass
        )
    }

    /// The verdict that the report encodes.
    pub fn conformity(&self) -> Conformity {
        self.conformity
    }

    /// The premises of this result, in frame order.
    pub fn premises(&self) -> &[RulePremise] {
        &self.premises
    }

    /// Open windows that this rule reads.
    pub fn windows(&self) -> &[String] {
        &self.windows
    }
}

/// The result of one rule.
pub struct Outcome {
    rule: String,
    kind: RuleKind,
    decision: Decision,
    result: RuleResult,
    gap: bool,
    violations: Vec<Violation>,
}

impl Outcome {
    /// The rule id.
    pub fn rule(&self) -> &str {
        &self.rule
    }

    /// The rule kind.
    pub fn kind(&self) -> RuleKind {
        self.kind
    }

    /// The decision, including the reason of an UNKNOWN.
    pub fn decision(&self) -> &Decision {
        &self.decision
    }

    /// The verdict and its evidence. A named gap is rendered separately.
    pub fn result(&self) -> &RuleResult {
        &self.result
    }

    /// The named gap that takes the place of a rule row.
    pub fn gap(&self) -> Option<&Reason> {
        self.gap.then(|| self.decision.reason()).flatten()
    }

    /// The violations of the rule, in the order of their ids.
    pub fn violations(&self) -> &[Violation] {
        &self.violations
    }
}

pub(crate) fn decide(
    model: &Model,
    rule: &Rule,
    found: Result<Vec<Violation>, Reason>,
    tree_hold: Option<&Reason>,
    test_scope: Option<&Reason>,
) -> Outcome {
    let id = head_of(rule).id().as_text();
    let (mut decision, violations) = match found {
        Ok(found) if !found.is_empty() => (Decision::fail(), found),
        Ok(found) => (Decision::from_scope(model.prove_scope(rule)), found),
        Err(reason) => (Decision::unknown(reason), Vec::new()),
    };
    if matches!(decision.verdict(), Verdict::Pass(_)) && !decision.passes(model, id) {
        decision = Decision::unknown(Part::ForeignRule.into());
    }
    let mut gap = matches!(decision.reason(), Some(Reason::Unsupported(_)));
    if let Some(reason) = tree_hold.filter(|_| matches!(decision.verdict(), Verdict::Pass(_))) {
        decision = Decision::unknown(reason.clone());
        gap = true;
    }
    let decision = hold_pass(decision, test_scope);
    let (result, window_hold) = RuleResult::new(decision.verdict().into())
        .with_declared(|| archkeel_model::rule_premises(model, rule))
        .linked(model, model.rule_windows(rule));
    Outcome {
        rule: id.to_owned(),
        kind: kind_of(rule),
        decision: hold_pass(decision, window_hold.as_ref()),
        result,
        gap,
        violations,
    }
}

pub(crate) fn hold_pass(decision: Decision, hold: Option<&Reason>) -> Decision {
    match (decision.verdict(), hold) {
        (Verdict::Pass(_), Some(reason)) => Decision::unknown(reason.clone()),
        _ => decision,
    }
}
