// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Convert each model verdict to one explained rule row.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_contract::fixed_runtime_load::FixedRuntimeLoadRule;
use archkeel_eval::{Decision, Inventory, Outcome, RuleResult, RuntimeLoad, UmlOutcome, UmlResult};
use archkeel_model::{Model, ModelTree, Reason, UmlGap, UmlTarget, Window};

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
    pub(super) decisions: Vec<(String, Decision)>,
    pub(super) explain: explain::Collected,
    pub(super) windows: BTreeMap<String, Vec<Window>>,
    pub(super) window_inventory: BTreeMap<String, InventoryCoverage>,
    pub(super) rule_windows: BTreeMap<String, RuleWindows>,
    pub(super) window_patterns: BTreeMap<String, BTreeMap<String, PatternCoverage>>,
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
        let verdict = RuleVerdict::from(result.conformity());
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
        if verdict == RuleVerdict::Fail {
            self.violations.insert(id.clone(), count);
            self.details.insert(
                id.clone(),
                outcome
                    .violations()
                    .iter()
                    .map(ViolationDetail::of)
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
        let verdict = outcome.result.conformity().into();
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
        models: Result<&ModelTree, &Reason>,
        outcome: &mut Inventory,
    ) -> Result<(), BuildError> {
        let id = rule.windows_id();
        if !self.seen.insert(id.clone()) {
            return Err(BuildError::DuplicateRule { rule: id });
        }
        let kind = FixedRuntimeLoadRule::WINDOWS_KIND;
        self.explain.built_in(&id, kind);
        let open: Vec<_> = outcome
            .violations()
            .map(ViolationDetail::unapproved_window)
            .collect();
        if !open.is_empty() {
            self.violations.insert(id.clone(), open.len());
            self.details.insert(id.clone(), open);
        }
        if let (Ok(tree), Some(findings)) = (models, outcome.findings.take()) {
            self.window_inventory.insert(
                id.clone(),
                InventoryCoverage {
                    count: findings.len(),
                    complete: outcome.complete,
                },
            );
            self.window_inventory(&id, tree.root().window_pattern_inventory(), findings);
        }
        if let Some(why) = outcome.decision.reason() {
            self.unknown(&id, why)?;
        }
        self.evidence(&id, &outcome.result);
        self.rules
            .insert(id, (kind.to_owned(), outcome.result.conformity().into()));
        Ok(())
    }

    fn window_inventory(&mut self, id: &str, patterns: Vec<(&str, usize)>, findings: Vec<Window>) {
        for (pattern_id, expected) in patterns {
            let ids: Vec<_> = findings
                .iter()
                .filter(|window| window.approved_pattern_id() == Some(pattern_id))
                .map(|window| window.id.clone())
                .collect();
            self.window_patterns
                .entry(id.to_owned())
                .or_default()
                .insert(
                    pattern_id.to_owned(),
                    PatternCoverage {
                        expected,
                        accepted: RuleWindows {
                            count: ids.len(),
                            ids,
                        },
                    },
                );
        }
        self.windows.insert(id.to_owned(), findings);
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
        target: Option<(String, UmlTarget)>,
        evaluated: Option<&UmlResult>,
        run: Option<&Reason>,
        gaps: &mut BTreeMap<String, Reason>,
    ) -> Result<bool, BuildError> {
        let Some((id, target)) = target else {
            return Ok(false);
        };
        if !self.seen.insert(id.clone()) {
            return Err(BuildError::DuplicateRule { rule: id });
        }
        let Some(outcome) = evaluated else {
            let gap = match target {
                UmlTarget::Gap(gap) => gap,
                UmlTarget::Compare(found) => {
                    let (entities, relationships, scopes) = found.counts();
                    UmlGap::NotCompared {
                        entities,
                        relationships,
                        scopes,
                    }
                }
            };
            gaps.insert(id, run.cloned().unwrap_or(Reason::Uml(gap)));
            return Ok(false);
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
        self.rules.insert(
            id,
            ("uml_target".to_owned(), outcome.result.conformity().into()),
        );
        Ok(true)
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
