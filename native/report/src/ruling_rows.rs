// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Convert each model verdict to one explained rule row.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_contract::fixed_runtime_load::FixedRuntimeLoadRule;
use archkeel_eval::{
    Decision, Inventory, Outcome, RejectedApproval, RuleResult, RuntimeLoad, UmlOutcome, UmlResult,
    WindowApprovals, WindowDecision,
};
use archkeel_model::{Model, Reason, Window, WindowComponent};

use crate::{
    build_error::BuildError, head::RuleVerdict, status::Unexplained,
    violation_detail::ViolationDetail, why::WhyUnknown,
};

#[path = "explain.rs"]
pub(super) mod explain;

#[derive(Default)]
pub(super) struct Rows {
    seen: BTreeSet<String>,
    pub(super) rules: BTreeMap<String, (String, RuleVerdict)>,
    pub(super) explained: BTreeMap<String, String>,
    pub(super) violations: BTreeMap<String, usize>,
    pub(super) details: BTreeMap<String, Vec<ViolationDetail>>,
    pub(super) unknown_kinds: BTreeMap<String, WhyUnknown>,
    pub(super) causes: BTreeMap<String, Reason>,
    pub(super) beyond: BTreeMap<String, String>,
    pub(super) premises: BTreeMap<String, Vec<crate::assumed::Premise>>,
    pub(super) fail_from_declared_reach: BTreeMap<String, Vec<String>>,
    pub(super) decisions: Vec<(String, Decision)>,
    pub(super) explain: explain::Collected,
    pub(super) windows: BTreeMap<String, Vec<PublishedWindow>>,
    pub(super) window_inventory: BTreeMap<String, InventoryCoverage>,
    pub(super) rule_windows: BTreeMap<String, RuleWindows>,
    pub(super) rule_holds: BTreeMap<String, Vec<crate::run_scope::RuleHold>>,
    pub(super) window_patterns: BTreeMap<String, BTreeMap<String, PatternCoverage>>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub(crate) struct PublishedWindow {
    #[serde(flatten)]
    pub(crate) observed: Window,
    component: ComponentAssignment,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) approval: Option<WindowDecision>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    rejected_approvals: Vec<RejectedApproval>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum ComponentAssignment {
    Assigned {
        component_id: String,
        contract_digest: String,
        module_fact_id: String,
        evidence: String,
    },
    Unresolved,
}

impl PublishedWindow {
    fn of(observed: Window, model: &Model, approvals: &WindowApprovals) -> Self {
        let component = match model.window_component(&observed) {
            WindowComponent::Assigned {
                component_id,
                module_fact_id,
                evidence,
            } => ComponentAssignment::Assigned {
                component_id: component_id.to_owned(),
                contract_digest: model.contract().digest().as_text().to_owned(),
                module_fact_id: module_fact_id.to_owned(),
                evidence: evidence.to_owned(),
            },
            WindowComponent::Unresolved => ComponentAssignment::Unresolved,
        };
        let approval = approvals.get(&observed.id).cloned();
        let rejected_approvals = approvals.rejected(&observed.id).to_vec();
        Self {
            observed,
            component,
            approval,
            rejected_approvals,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub(super) struct InventoryCoverage {
    count: usize,
    complete: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub(super) struct RuleWindows {
    count: usize,
    pub(super) ids: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub(super) struct PatternCoverage {
    expected: usize,
    accepted: RuleWindows,
}

impl Rows {
    fn evidence(&mut self, rule: &str, result: &RuleResult) {
        if !result.holds().is_empty() {
            self.rule_holds.insert(
                rule.to_owned(),
                result
                    .holds()
                    .iter()
                    .map(crate::run_scope::RuleHold::of)
                    .collect(),
            );
        }
        let windows = result.windows();
        if !windows.is_empty() {
            self.rule_windows.insert(
                rule.to_owned(),
                RuleWindows {
                    count: windows.len(),
                    ids: windows.to_vec(),
                },
            );
        }
        let premises = result.premises();
        if !premises.is_empty() {
            self.premises.insert(
                rule.to_owned(),
                premises.iter().map(crate::assumed::Premise::of).collect(),
            );
        }
    }

    /// Encode the evaluated rule or its named gap.
    pub(super) fn add(
        &mut self,
        outcome: &Outcome,
        model: &Model,
        gaps: &mut BTreeMap<String, Reason>,
    ) -> Result<(), BuildError> {
        let id = outcome.rule().to_owned();
        if !self.seen.insert(id.clone()) {
            return Err(BuildError::DuplicateRule { rule: id });
        }
        let result = outcome.result();
        self.evidence(&id, result);
        if let Some(reason) = outcome.gap() {
            gaps.insert(id, reason.clone());
            return Ok(());
        }
        let verdict = result.conformity();
        if matches!(verdict, RuleVerdict::Pass | RuleVerdict::ConditionalPass) {
            if let Some(why) = crate::beyond::reason(model) {
                self.beyond.insert(id.clone(), why);
            }
        }
        if let Some(reason) = outcome.decision().reason() {
            self.unknown(&id, reason)?;
        }
        let count = outcome.violations().len();
        fits(verdict, count, &id)?;
        let component_id = |label: &str| {
            let component = model.component_by_id(model.component(label)?)?;
            Some(component.id().as_text().to_owned())
        };
        if verdict == RuleVerdict::Fail {
            if !outcome.declared_reach().is_empty() {
                self.fail_from_declared_reach
                    .insert(id.clone(), outcome.declared_reach().to_vec());
            }
            self.violations.insert(id.clone(), count);
            self.details.insert(
                id.clone(),
                outcome
                    .violations()
                    .iter()
                    .map(|violation| ViolationDetail::of(violation, component_id))
                    .collect(),
            );
        }
        let kind = crate::kind::word(outcome.kind()).to_owned();
        self.rules.insert(id.clone(), (kind, verdict));
        self.decisions.push((id, outcome.decision().clone()));
        Ok(())
    }

    /// Encode the fixed runtime load result and its violations.
    pub(super) fn fixed_runtime_load(
        &mut self,
        rule: &FixedRuntimeLoadRule,
        outcome: &RuntimeLoad<'_>,
    ) -> Result<RuleVerdict, BuildError> {
        let id = rule.id();
        if !self.seen.insert(id.clone()) {
            return Err(BuildError::DuplicateRule { rule: id });
        }
        let loads = outcome.loads;
        self.explain.built_in(&id, FixedRuntimeLoadRule::KIND);
        let verdict = outcome.result.conformity();
        if !loads.is_empty() {
            self.violations.insert(id.clone(), loads.len());
            self.details.insert(
                id.clone(),
                loads
                    .iter()
                    .map(ViolationDetail::fixed_runtime_load)
                    .collect(),
            );
        }
        if let Some(reason) = outcome.decision.reason() {
            self.unknown(&id, reason)?;
        }
        self.evidence(&id, &outcome.result);
        self.rules
            .insert(id, (FixedRuntimeLoadRule::KIND.to_owned(), verdict));
        Ok(verdict)
    }

    pub(super) fn windows_accepted(
        &mut self,
        rule: &FixedRuntimeLoadRule,
        model: Option<(&Model, &WindowApprovals)>,
        outcome: Inventory,
    ) -> Result<(), BuildError> {
        let id = rule.windows_id();
        if !self.seen.insert(id.clone()) {
            return Err(BuildError::DuplicateRule { rule: id });
        }
        let kind = FixedRuntimeLoadRule::WINDOWS_KIND;
        self.explain.built_in(&id, kind);
        let mut open: Vec<_> = outcome
            .violations()
            .map(ViolationDetail::unapproved_window)
            .collect();
        if let (Some((model, approvals)), Some(findings)) = (model, outcome.findings) {
            self.window_inventory.insert(
                id.clone(),
                InventoryCoverage {
                    count: findings.len(),
                    complete: outcome.complete,
                },
            );
            self.window_inventory(&id, model, approvals, findings);
            let owners: BTreeMap<_, _> = self.windows[&id]
                .iter()
                .filter_map(|window| match &window.component {
                    ComponentAssignment::Assigned { component_id, .. } => {
                        Some((window.observed.id.as_str(), component_id))
                    }
                    ComponentAssignment::Unresolved => None,
                })
                .collect();
            for finding in &mut open {
                finding.source_component = finding
                    .window_id
                    .as_deref()
                    .and_then(|id| owners.get(id).copied())
                    .cloned();
            }
        }
        if !open.is_empty() {
            self.violations.insert(id.clone(), open.len());
            self.details.insert(id.clone(), open);
        }
        if let Some(why) = outcome.decision.reason() {
            self.unknown(&id, why)?;
        }
        self.evidence(&id, &outcome.result);
        self.rules
            .insert(id, (kind.to_owned(), outcome.result.conformity()));
        Ok(())
    }

    fn window_inventory(
        &mut self,
        id: &str,
        model: &Model,
        approvals: &WindowApprovals,
        findings: Vec<Window>,
    ) {
        let mut accepted: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        for window in &findings {
            if let Some(decision) = approvals.get(&window.id) {
                accepted
                    .entry(&decision.pattern_id)
                    .or_default()
                    .push(window.id.clone());
            }
        }
        let patterns = model
            .contract()
            .declarations()
            .iter()
            .flat_map(|declaration| declaration.window_patterns());
        for pattern in patterns {
            let pattern_id = pattern.id();
            let ids = accepted.remove(pattern_id).unwrap_or_default();
            self.window_patterns
                .entry(id.to_owned())
                .or_default()
                .insert(
                    pattern_id.to_owned(),
                    PatternCoverage {
                        expected: 1,
                        accepted: RuleWindows {
                            count: ids.len(),
                            ids,
                        },
                    },
                );
        }
        self.windows.insert(
            id.to_owned(),
            findings
                .into_iter()
                .map(|window| PublishedWindow::of(window, model, approvals))
                .collect(),
        );
    }

    fn unknown(&mut self, id: &str, reason: &Reason) -> Result<(), BuildError> {
        let why = reason.to_string();
        if why.is_empty() {
            return Err(BuildError::Unexplained(vec![
                Unexplained::UnknownWithoutRow,
            ]));
        }
        self.explained.insert(id.to_owned(), why);
        self.unknown_kinds
            .insert(id.to_owned(), WhyUnknown::of(reason));
        self.causes.insert(id.to_owned(), reason.clone());
        Ok(())
    }

    /// The UML row reads the root model. It never enters `decisions` (AD-470, AD-494).
    pub(super) fn uml(
        &mut self,
        id: String,
        evaluated: Result<UmlResult, Reason>,
        gaps: &mut BTreeMap<String, Reason>,
    ) -> Result<(), BuildError> {
        if !self.seen.insert(id.clone()) {
            return Err(BuildError::DuplicateRule { rule: id });
        }
        let outcome = match evaluated {
            Ok(outcome) => outcome,
            Err(reason) => {
                gaps.insert(id, reason);
                return Ok(());
            }
        };
        match &outcome.comparison {
            UmlOutcome::Pass => {}
            UmlOutcome::Fail(diffs) => {
                self.violations.insert(id.clone(), diffs.len());
                self.details
                    .insert(id.clone(), diffs.iter().map(ViolationDetail::uml).collect());
            }
            UmlOutcome::Unknown(gap) => {
                self.unknown(&id, &Reason::Uml(gap.clone()))?;
            }
        }
        self.evidence(&id, &outcome.result);
        self.rules
            .insert(id, ("uml_target".to_owned(), outcome.result.conformity()));
        Ok(())
    }
}

pub(super) fn fits(verdict: RuleVerdict, count: usize, id: &str) -> Result<(), BuildError> {
    match (verdict, count) {
        (RuleVerdict::Fail, 0) => Err(BuildError::Unexplained(vec![
            Unexplained::FailWithoutViolation,
        ])),
        (RuleVerdict::Fail, _)
        | (RuleVerdict::Pass | RuleVerdict::ConditionalPass | RuleVerdict::Unknown, 0) => Ok(()),
        (RuleVerdict::Pass | RuleVerdict::ConditionalPass | RuleVerdict::Unknown, _) => {
            Err(BuildError::ReasonMismatch {
                rule: id.to_owned(),
            })
        }
    }
}
