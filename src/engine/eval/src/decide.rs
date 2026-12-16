// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The status fold of one rule.
//!
//! Eval keeps violations and holds together. A violation gives FAIL. Without a violation, a hold
//! gives UNKNOWN, an applicable approval gives CONDITIONAL PASS, and complete evidence gives PASS.

use archkeel_contract::{head_of, kind_of, Rule, RuleKind};
#[cfg(test)]
use archkeel_model::Part;
use archkeel_model::{Cause, Model, PremiseKind, Reason, UsedPremise};

#[cfg(test)]
use crate::verdict::Decision;
use crate::verdict::ScopeComplete;
use crate::violation::{Check, Violation};
use crate::{RulePremise, WindowApprovals, WindowDecision};

/// The result of a rule, a part or a system, ordered by strength of finding.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    ::serde::Serialize,
    ::serde::Deserialize,
    ::schemars::JsonSchema,
)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Conformity {
    /// Conformity is proven in the checked scope.
    Pass,
    /// Conformity holds under an approved premise.
    ConditionalPass,
    /// The evidence is not enough for a verdict.
    Unknown,
    /// A violation is proven.
    Fail,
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
    pub(crate) fn fold(parts: impl IntoIterator<Item = Self>) -> Option<Self> {
        parts.into_iter().max()
    }
}

/// The verdict of a frame row and the evidence it cites.
pub struct RuleResult {
    conformity: Conformity,
    proof: Option<ScopeComplete>,
    premises: Vec<RulePremise>,
    windows: Vec<String>,
    holds: Vec<Reason>,
}

impl RuleResult {
    pub(crate) fn new(conformity: Conformity) -> Self {
        Self {
            conformity,
            proof: None,
            premises: Vec::new(),
            windows: Vec::new(),
            holds: Vec::new(),
        }
    }

    pub(crate) fn pass(model: &Model, rule: &str) -> Self {
        Self {
            proof: Some(ScopeComplete::for_rule(model, rule)),
            ..Self::new(Conformity::Pass)
        }
    }

    pub(crate) fn linked(mut self, approvals: &WindowApprovals, ids: Vec<String>) -> Self {
        for id in ids {
            if approvals.get(&id).is_none() {
                self.windows.push(id);
            }
        }
        self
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

    pub(crate) fn with_declared(mut self, premises: Vec<UsedPremise>) -> Self {
        self.add_holds(
            premises
                .into_iter()
                .map(|premise| Cause::Receipt(unapproved_premise(premise.kind)).into()),
        );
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

    /// The primary reason of an UNKNOWN result.
    pub fn reason(&self) -> Option<&Reason> {
        (self.conformity == Conformity::Unknown)
            .then(|| self.holds.first())
            .flatten()
    }

    /// True for a PASS or CONDITIONAL PASS of `rule` over `model`.
    pub fn passes(&self, model: &Model, rule: &str) -> bool {
        self.can_pass()
            && self
                .proof
                .as_ref()
                .is_some_and(|proof| proof.covers(model, rule))
    }

    pub(crate) fn add_holds(&mut self, holds: impl IntoIterator<Item = Reason>) {
        for hold in holds {
            if !self.holds.contains(&hold) {
                self.holds.push(hold);
            }
        }
        if !self.holds.is_empty() && self.can_pass() {
            self.conformity = Conformity::Unknown;
            self.proof = None;
            self.premises.clear();
        }
    }
}

fn unapproved_premise(kind: PremiseKind) -> &'static str {
    match kind {
        PremiseKind::Declared(
            archkeel_contract::PremiseName::StaticPagesServedFromTheirDirectory,
        ) => "static_pages_served_from_their_directory is declared but has no approved decision",
        PremiseKind::Declared(archkeel_contract::PremiseName::StandardLibraryUnchanged) => {
            "standard_library_unchanged is declared but has no approved decision"
        }
        PremiseKind::Declared(archkeel_contract::PremiseName::UserCodeOutsideProduct) => {
            "user_code_outside_product is declared but has no approved decision"
        }
        PremiseKind::TrojanHorseReach => "trojan_horse_reach has no approved decision",
        PremiseKind::ExternalUser => "external_user has no approved decision",
        PremiseKind::ApprovedWindow => "an approved_window premise has no approved decision",
    }
}

/// Whether an evaluated cross-component access is covered by a grant or undecided due to a hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccessVerdict {
    /// Eval proved a grant permits this access.
    Covered,
    /// Eval could not prove conformity for this access due to incomplete or ambiguous evidence.
    Undecided,
}

/// Authoritative per-access conformance decision emitted by `complete_requires` evaluation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccessDecision {
    /// The `complete_requires` rule id.
    pub rule: String,
    /// Covered or undecided verdict for this access.
    pub verdict: AccessVerdict,
    /// Observed fact id (for example `IMP-...` for an import crossing) when applicable.
    pub fact_id: Option<String>,
    /// Evidence record ids (`EVD-...`) tying this decision to observed source sites.
    pub evidence: Vec<String>,
    /// Consuming component label.
    pub source_component: String,
    /// Target component label.
    pub target_component: String,
    /// Observed target binding (`module:symbol` or `module`) when known.
    pub observed_binding: Option<String>,
    /// Authoritative contract declaration reference when covered.
    pub contract_declaration: Option<String>,
    /// Matched `interface.operation`, selector, or type binding when covered.
    pub granted_operation: Option<String>,
    /// Hold reason when `verdict` is `AccessVerdict::Undecided`.
    pub reason: Option<String>,
    /// Internal marker for decisions backed by a grant carrying `uses` constraints.
    pub(crate) uses_constrained: bool,
}

/// The result of one rule.
pub struct Outcome {
    rule: String,
    kind: RuleKind,
    result: RuleResult,
    #[cfg(test)]
    test_decision: std::cell::OnceCell<Decision>,
    gap: bool,
    violations: Vec<Violation>,
    declared_reach: Vec<String>,
    pub(crate) access_decisions: Vec<AccessDecision>,
    pub(crate) unused_allowances: Vec<crate::selection::UnusedAllowance>,
}

impl Outcome {
    pub(crate) fn into_observations(self) -> Check {
        Check {
            violations: self.violations,
            holds: self.result.holds,
        }
    }

    /// The rule id.
    pub fn rule(&self) -> &str {
        &self.rule
    }

    /// The rule kind.
    pub fn kind(&self) -> RuleKind {
        self.kind
    }

    /// View this rule's verdict and primary hold as a `Decision` for unit tests.
    #[cfg(test)]
    pub(crate) fn decision(&self) -> &Decision {
        self.test_decision
            .get_or_init(|| match self.result.conformity() {
                Conformity::Fail => Decision::fail(),
                Conformity::Unknown => Decision::unknown(
                    self.result
                        .reason()
                        .cloned()
                        .unwrap_or_else(|| Part::ForeignRule.into()),
                ),
                Conformity::Pass | Conformity::ConditionalPass => match &self.result.proof {
                    Some(proof) => Decision::from_proof(proof.clone()),
                    None => Decision::unknown(Part::ForeignRule.into()),
                },
            })
    }

    /// The verdict and its evidence. A named gap is rendered separately.
    pub fn result(&self) -> &RuleResult {
        &self.result
    }

    /// The named gap that takes the place of a rule row.
    pub fn gap(&self) -> Option<&Reason> {
        self.gap.then(|| self.result.reason()).flatten()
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

    /// Exception entries that the rule assessment proves unused.
    pub fn unused_allowances(&self) -> impl Iterator<Item = (&'static str, usize, &str)> {
        self.unused_allowances
            .iter()
            .map(|entry| (entry.field, entry.index, entry.entry.as_str()))
    }

    /// Authoritative per-access conformance decisions emitted for `complete_requires`.
    pub fn access_decisions(&self) -> &[AccessDecision] {
        &self.access_decisions
    }
}

#[derive(Default)]
pub(crate) struct RuleEvidence {
    pub(crate) exceptions: std::collections::BTreeSet<String>,
    pub(crate) holds: Vec<Reason>,
    pub(crate) windows: Vec<String>,
    pub(crate) premises: Vec<UsedPremise>,
}

pub(crate) fn decide(
    model: Result<&Model, &Reason>,
    rule: &Rule,
    found: Check,
    tree_hold: Option<&Reason>,
    test_scope: Option<&Reason>,
    approvals: &WindowApprovals,
    evidence: RuleEvidence,
) -> Outcome {
    let id = head_of(rule).id().as_text();
    let primary = found.holds.first().or(evidence.holds.first());
    let mut result = if !found.violations.is_empty() {
        RuleResult::new(Conformity::Fail)
    } else if let (Ok(model), None) = (model, primary) {
        RuleResult::pass(model, id)
    } else {
        RuleResult::new(Conformity::Unknown)
    };
    let gap = ((model.is_err() || matches!(primary, Some(Reason::Unsupported(_))))
        && found.violations.is_empty())
        || (result.can_pass() && tree_hold.is_some());
    result.add_holds(model.err().cloned());
    result.add_holds(found.holds);
    result.add_holds(evidence.holds);
    result.add_holds(tree_hold.cloned());
    result.add_holds(test_scope.cloned());
    let (missing, users) =
        crate::premises::reviewed(id, evidence.premises, &approvals.external_users);
    let mut result = result
        .with_declared(missing)
        .linked(approvals, evidence.windows);
    if result.can_pass() && !users.is_empty() {
        result.conformity = result.conformity.under_premise();
        result.premises.extend(users);
    }
    if result.can_pass() && !evidence.exceptions.is_empty() {
        result.conformity = result.conformity.under_premise();
        for owner in evidence.exceptions {
            result.premises.push(RulePremise::ExactSource(owner));
        }
    }
    let declared_reach = match model {
        Ok(model) => crate::premises::declared_reach(
            &found.violations,
            model.graph().trojan_horses().applied(),
        ),
        Err(_) => Vec::new(),
    };
    Outcome {
        rule: id.to_owned(),
        kind: kind_of(rule),
        result,
        #[cfg(test)]
        test_decision: std::cell::OnceCell::new(),
        gap,
        violations: found.violations,
        declared_reach,
        access_decisions: Vec::new(),
        unused_allowances: Vec::new(),
    }
}

#[cfg(test)]
#[test]
fn an_open_window_keeps_independent_verdicts_and_holds() {
    let result = |conformity| {
        RuleResult::new(conformity).with_declared(vec![UsedPremise {
            kind: PremiseKind::TrojanHorseReach,
            subject: "site".to_owned(),
        }])
    };
    let passing = result(Conformity::Pass);
    assert_eq!(passing.conformity(), Conformity::Unknown);
    assert!(passing.premises().is_empty());
    assert_eq!(passing.holds().len(), 1);
    for (before, expected) in [
        (RuleResult::new(Conformity::Pass), Conformity::Pass),
        (passing, Conformity::Unknown),
        (result(Conformity::Fail), Conformity::Fail),
    ] {
        let ids = vec!["UNKNOWN-window".to_owned()];
        let holds = before.holds().len();
        let after = before.linked(&WindowApprovals::default(), ids.clone());
        assert_eq!(after.conformity(), expected);
        assert!(after.premises().is_empty());
        assert_eq!(after.windows(), ids);
        assert_eq!(after.holds().len(), holds);
    }
}

#[cfg(test)]
#[test]
fn an_approved_window_can_make_a_conditional_pass() {
    use archkeel_contract::DecidedBy;
    let approval = WindowDecision {
        premise_id: "P-approved".to_owned(),
        decided_by: DecidedBy::Architect,
        authored_by: DecidedBy::Agent,
        approved_by: "Reviewer".to_owned(),
        pattern_id: "APPROVAL".to_owned(),
    };
    let declared = || {
        vec![UsedPremise {
            kind: PremiseKind::Declared(
                archkeel_contract::PremiseName::StaticPagesServedFromTheirDirectory,
            ),
            subject: "written Rust inventory".to_owned(),
        }]
    };
    let approved = RuleResult::new(Conformity::Pass).approved([&approval]);
    assert_eq!(approved.conformity(), Conformity::ConditionalPass);
    assert_eq!(approved.premises().len(), 1);
    let unsupported = approved.with_declared(declared());
    assert_eq!(unsupported.conformity(), Conformity::Unknown);
    assert!(unsupported.premises().is_empty());
    assert_eq!(unsupported.holds().len(), 1);
    assert!(format!("{:?}", unsupported.holds()[0])
        .contains("static_pages_served_from_their_directory"));
    let failed = RuleResult::new(Conformity::Fail)
        .approved([&approval])
        .with_declared(declared());
    assert_eq!(failed.conformity(), Conformity::Fail);
    assert!(failed.premises().is_empty());
    assert_eq!(failed.holds().len(), 1);
    assert!(format!("{:?}", failed.holds()[0]).contains("static_pages_served_from_their_directory"));

    let existing = Cause::Receipt("a separate missing fact").into();
    let mut unknown = RuleResult::new(Conformity::Unknown);
    unknown.add_holds([existing]);
    let unknown = unknown.with_declared(declared());
    assert_eq!(unknown.conformity(), Conformity::Unknown);
    assert_eq!(unknown.holds().len(), 2);
    assert!(
        format!("{:?}", unknown.holds()[1]).contains("static_pages_served_from_their_directory")
    );
}

#[cfg(test)]
#[test]
fn a_static_page_premise_cannot_make_a_conditional_pass() {
    let static_page = RuleResult::new(Conformity::Pass).with_declared(vec![
        UsedPremise {
            kind: PremiseKind::Declared(
                archkeel_contract::PremiseName::StaticPagesServedFromTheirDirectory,
            ),
            subject: "P-pages".to_owned(),
        },
        UsedPremise {
            kind: PremiseKind::TrojanHorseReach,
            subject: "another gap".to_owned(),
        },
    ]);
    assert_eq!(static_page.conformity(), Conformity::Unknown);
    assert!(format!("{:?}", static_page.holds()[0])
        .contains("static_pages_served_from_their_directory"));
    assert_eq!(
        static_page.holds()[1],
        Cause::Receipt("trojan_horse_reach has no approved decision").into()
    );
}
