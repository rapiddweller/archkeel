// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Convert each model verdict to one explained rule row.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_contract::fixed_runtime_load::FixedRuntimeLoadRule;
use archkeel_eval::{
    Inventory, Outcome, RuleResult, RuntimeLoad, UmlOutcome, UmlResult, WindowApprovals,
};
use archkeel_model::{Model, Reason, Window};

use crate::{
    build_error::BuildError,
    head::Status,
    rule_publication::{
        AccessConformanceRow, ComponentAssignment, InventoryCoverage, PatternCoverage,
        PublishedWindow, RuleWindows,
    },
    status::Unexplained,
    violation_detail::ViolationDetail,
    why::WhyUnknown,
};

#[path = "explain/mod.rs"]
pub(super) mod explain;

#[derive(Default)]
pub(super) struct Rows {
    seen: BTreeSet<String>,
    pub(super) declared_rules: BTreeSet<String>,
    pub(super) builtin_checks: BTreeSet<String>,
    pub(super) rules: BTreeMap<String, (String, Status)>,
    pub(super) explained: BTreeMap<String, String>,
    pub(super) violations: BTreeMap<String, usize>,
    pub(super) details: BTreeMap<String, Vec<ViolationDetail>>,
    pub(super) unknown_kinds: BTreeMap<String, WhyUnknown>,
    pub(super) causes: BTreeMap<String, Reason>,
    pub(super) premises: BTreeMap<String, Vec<crate::assumed::Premise>>,
    pub(super) fail_from_declared_reach: BTreeMap<String, Vec<String>>,
    pub(super) explain: explain::Collected,
    pub(super) windows: BTreeMap<String, Vec<PublishedWindow>>,
    pub(super) window_inventory: BTreeMap<String, InventoryCoverage>,
    pub(super) rule_windows: BTreeMap<String, RuleWindows>,
    pub(super) rule_holds: BTreeMap<String, Vec<crate::run_scope::RuleHold>>,
    pub(super) window_patterns: BTreeMap<String, BTreeMap<String, PatternCoverage>>,
    pub(super) access_decisions: Vec<AccessConformanceRow>,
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
        model: Option<&Model>,
        gaps: &mut BTreeMap<String, Reason>,
    ) -> Result<(), BuildError> {
        let id = outcome.rule().to_owned();
        if !self.seen.insert(id.clone()) {
            return Err(BuildError::DuplicateRule { rule: id });
        }
        if model.is_none_or(|model| {
            model
                .contract()
                .rules()
                .iter()
                .any(|rule| archkeel_contract::head_of(rule).id().as_text() == id)
        }) {
            self.declared_rules.insert(id.clone());
        } else {
            self.builtin_checks.insert(id.clone());
        }
        let result = outcome.result();
        self.evidence(&id, result);
        if let Some(reason) = outcome.gap() {
            gaps.insert(id, reason.clone());
            return Ok(());
        }
        let verdict = result.conformity();
        if let Some(reason) = result.reason() {
            self.unknown(&id, reason)?;
        }
        let count = outcome.violations().len();
        fits(verdict, count, &id)?;
        if verdict == Status::Fail {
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
                    .map(|violation| ViolationDetail::of(violation, model))
                    .collect(),
            );
        }
        let kind = crate::kind::word(outcome.kind()).to_owned();
        self.rules.insert(id, (kind, verdict));
        self.access_decisions.extend(
            outcome
                .access_decisions()
                .iter()
                .map(AccessConformanceRow::of),
        );
        Ok(())
    }

    /// Encode the fixed runtime load result and its violations.
    pub(super) fn fixed_runtime_load(
        &mut self,
        rule: &FixedRuntimeLoadRule,
        outcome: &RuntimeLoad<'_>,
    ) -> Result<(), BuildError> {
        let id = rule.id();
        if !self.seen.insert(id.clone()) {
            return Err(BuildError::DuplicateRule { rule: id });
        }
        self.builtin_checks.insert(id.clone());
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
        if let Some(reason) = outcome.result.reason() {
            self.unknown(&id, reason)?;
        }
        self.evidence(&id, &outcome.result);
        self.rules
            .insert(id, (FixedRuntimeLoadRule::KIND.to_owned(), verdict));
        Ok(())
    }

    pub(super) fn windows_accepted(
        &mut self,
        rule: &FixedRuntimeLoadRule,
        model: Option<(&Model, &WindowApprovals)>,
        outcome: &Inventory,
    ) -> Result<(), BuildError> {
        let id = rule.windows_id();
        if !self.seen.insert(id.clone()) {
            return Err(BuildError::DuplicateRule { rule: id });
        }
        self.builtin_checks.insert(id.clone());
        let kind = FixedRuntimeLoadRule::WINDOWS_KIND;
        self.explain.built_in(&id, kind);
        let mut open: Vec<_> = outcome
            .violations()
            .map(ViolationDetail::unapproved_window)
            .collect();
        if let (Some((model, approvals)), Some(findings)) = (model, outcome.findings.as_ref()) {
            self.window_inventory.insert(
                id.clone(),
                InventoryCoverage {
                    count: findings.len(),
                    complete: outcome.complete,
                    observations: outcome.observations.clone(),
                    class_drafts: approvals.classes().to_vec(),
                },
            );
            self.window_inventory(&id, model, approvals, findings.clone());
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
        if let Some(why) = outcome.result.reason() {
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
                        expected: pattern.expected(),
                        delta: approvals.delta(pattern_id).cloned(),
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
        id: &str,
        evaluated: Result<&UmlResult, &Reason>,
        gaps: &mut BTreeMap<String, Reason>,
    ) -> Result<(), BuildError> {
        let id = id.to_owned();
        if !self.seen.insert(id.clone()) {
            return Err(BuildError::DuplicateRule { rule: id });
        }
        self.declared_rules.insert(id.clone());
        let outcome = match evaluated {
            Ok(outcome) => outcome,
            Err(reason) => {
                gaps.insert(id, reason.clone());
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

pub(super) fn fits(verdict: Status, count: usize, id: &str) -> Result<(), BuildError> {
    match (verdict, count) {
        (Status::Fail, 0) => Err(BuildError::Unexplained(vec![
            Unexplained::FailWithoutViolation,
        ])),
        (Status::Fail, _) | (Status::Pass | Status::ConditionalPass | Status::Unknown, 0) => Ok(()),
        (Status::Pass | Status::ConditionalPass | Status::Unknown, _) => {
            Err(BuildError::ReasonMismatch {
                rule: id.to_owned(),
            })
        }
    }
}
