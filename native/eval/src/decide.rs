// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The status fold of one rule.
//!
//! Eval keeps violations and holds together. A violation gives FAIL. Without a violation, a hold
//! gives UNKNOWN, an applicable approval gives CONDITIONAL PASS, and complete evidence gives PASS.

use archkeel_contract::{head_of, kind_of, Rule, RuleKind};
use archkeel_model::{Cause, Model, Part, Reason, UsedPremise};

use crate::verdict::{Decision, Verdict};
use crate::violation::{Check, Violation};
use crate::{WindowApprovals, WindowDecision};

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

    pub(crate) fn under_premise(self) -> Self {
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
    holds: Vec<Reason>,
}

/// A premise on which a passing rule rests.
pub enum RulePremise {
    /// A declaration that eval applies to the check.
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
            holds: Vec::new(),
        }
    }

    pub(crate) fn linked(
        mut self,
        approvals: &WindowApprovals,
        ids: Vec<String>,
    ) -> (Self, Option<Reason>) {
        for id in ids {
            match approvals.get(&id) {
                Some(approval) => self.approve(approval),
                None => self.windows.push(id),
            }
        }
        let hold = (!self.windows.is_empty()).then(|| {
            Reason::from(Cause::Receipt(
                "an unapproved window can change what the rule reads",
            ))
        });
        self.add_holds(hold.iter().cloned());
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
        if !self.can_pass() {
            return self;
        }
        let declared = collect();
        if !declared.is_empty() {
            self.premises
                .extend(declared.into_iter().map(RulePremise::Declared));
            self.conformity = self.conformity.under_premise();
        }
        self
    }

    fn approve(&mut self, approval: &WindowDecision) {
        if self.can_pass()
            && !self
                .premises
                .iter()
                .any(|entry| matches!(entry, RulePremise::Approved(prior) if prior == approval))
        {
            self.premises.push(RulePremise::Approved(approval.clone()));
            self.conformity = self.conformity.under_premise();
        }
    }

    fn can_pass(&self) -> bool {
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

    /// What remains unproved, even when a violation decides the rule.
    pub fn holds(&self) -> &[Reason] {
        &self.holds
    }

    pub(crate) fn add_holds(&mut self, holds: impl IntoIterator<Item = Reason>) {
        for hold in holds {
            if !self.holds.contains(&hold) {
                self.holds.push(hold);
            }
        }
        if !self.holds.is_empty() && self.can_pass() {
            self.conformity = Conformity::Unknown;
            self.premises.clear();
        }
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
    declared_reach: Vec<String>,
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

    /// IDs of declarations that supply cited declared-only edges, in ID order.
    /// Every finding must cite such an edge. A hop can cite alternative suppliers.
    pub fn declared_reach(&self) -> &[String] {
        &self.declared_reach
    }

    /// What remains unproved, even when a violation decides the rule.
    pub fn holds(&self) -> &[Reason] {
        self.result.holds()
    }
}

pub(crate) struct RuleEvidence {
    pub(crate) holds: Vec<Reason>,
    pub(crate) windows: Vec<String>,
    pub(crate) premises: Vec<UsedPremise>,
}

pub(crate) fn decide(
    model: &Model,
    rule: &Rule,
    found: Check,
    tree_hold: Option<&Reason>,
    test_scope: Option<&Reason>,
    approvals: &WindowApprovals,
    evidence: RuleEvidence,
) -> Outcome {
    let id = head_of(rule).id().as_text();
    let mut decision = match (
        found.violations.is_empty(),
        found.holds.first().or(evidence.holds.first()),
    ) {
        (false, _) => Decision::fail(),
        (true, Some(reason)) => Decision::unknown(reason.clone()),
        (true, None) => Decision::pass(model, id),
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
    let mut result = RuleResult::new(decision.verdict().into());
    result.add_holds(found.holds);
    result.add_holds(evidence.holds);
    result.add_holds(tree_hold.cloned());
    result.add_holds(test_scope.cloned());
    result.add_holds(decision.reason().cloned());
    let (result, window_hold) = result
        .with_declared(|| evidence.premises)
        .linked(approvals, evidence.windows);
    let declared_reach =
        crate::premises::declared_reach(&found.violations, model.graph().trojan_horses().applied());
    Outcome {
        rule: id.to_owned(),
        kind: kind_of(rule),
        decision: hold_pass(decision, window_hold.as_ref()),
        result,
        gap,
        violations: found.violations,
        declared_reach,
    }
}

pub(crate) fn hold_pass(decision: Decision, hold: Option<&Reason>) -> Decision {
    match (decision.verdict(), hold) {
        (Verdict::Pass(_), Some(reason)) => Decision::unknown(reason.clone()),
        _ => decision,
    }
}

#[cfg(test)]
#[test]
fn an_open_window_holds_a_premised_pass_and_does_not_erase_a_failure() {
    use archkeel_model::PremiseKind;

    let result = |conformity| {
        RuleResult::new(conformity).with_declared(|| {
            vec![UsedPremise {
                kind: PremiseKind::TrojanHorseReach,
                subject: "site".to_owned(),
            }]
        })
    };
    let passing = result(Conformity::Pass);
    assert_eq!(passing.conformity(), Conformity::ConditionalPass);
    assert_eq!(passing.premises().len(), 1);
    for (before, expected) in [
        (passing, Conformity::Unknown),
        (result(Conformity::Fail), Conformity::Fail),
    ] {
        let ids = vec!["UNKNOWN-window".to_owned()];
        let (after, hold) = before.linked(&WindowApprovals::default(), ids.clone());
        assert_eq!(after.conformity(), expected);
        assert!(after.premises().is_empty());
        assert_eq!(after.windows(), ids);
        assert_eq!(after.holds(), hold.as_slice());
    }
}
