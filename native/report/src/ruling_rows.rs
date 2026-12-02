// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Convert each model verdict to one explained rule row.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_contract::fixed_runtime_load::FixedRuntimeLoadRule;
use archkeel_eval::Outcome;
use archkeel_model::{
    Cause, Decision, Model, ModelTree, Reason, UmlGap, UmlOutcome, UmlTarget,
    Verdict as ModelVerdict, Window, WindowDecision,
};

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
    pub(super) decisions: Vec<(String, Option<Decision>)>,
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
    pub(super) fn link_windows(&mut self, rule: &str, model: &Model, mut ids: Vec<String>) {
        let mut approved = Vec::new();
        ids.retain(|id| {
            let Some(premise) = model
                .graph()
                .windows()
                .get(id)
                .and_then(|w| w.approval.as_ref())
            else {
                return true;
            };
            approved.push(premise);
            false
        });
        self.approved(rule, approved);
        if !ids.is_empty() {
            self.rule_windows.insert(
                rule.to_owned(),
                RuleWindows {
                    count: ids.len(),
                    ids,
                },
            );
        }
    }

    fn approved<'a>(
        &mut self,
        rule: &str,
        decisions: impl IntoIterator<Item = &'a WindowDecision>,
    ) {
        if !self
            .rules
            .get(rule)
            .is_some_and(|(_, status)| *status == RuleVerdict::Pass)
        {
            return;
        }
        for decision in decisions {
            let premises = self.premises.entry(rule.to_owned()).or_default();
            if premises
                .iter()
                .any(|premise| premise.approval.as_ref() == Some(decision))
            {
                continue;
            }
            premises.push(crate::assumed::Premise {
                kind: archkeel_model::kind_word(archkeel_model::PremiseKind::ApprovedWindow)
                    .to_owned(),
                subject: decision.premise_id.clone(),
                approval: Some(decision.clone()),
            });
        }
    }

    fn approved_inventory(&mut self, rule: &str, model: &Model) {
        self.approved(
            rule,
            model
                .graph()
                .windows()
                .values()
                .filter_map(|window| window.approval.as_ref()),
        );
    }

    fn page_inventory_premises(&mut self, rule: &str, model: &Model) {
        let findings = model.window_findings();
        self.approved(
            rule,
            findings
                .iter()
                .filter_map(|window| window.approval.as_ref()),
        );
        if self
            .rules
            .get(rule)
            .is_some_and(|(_, status)| *status == RuleVerdict::Pass)
        {
            if let Some(premise) = model.page_load_premise() {
                self.premises
                    .entry(rule.to_owned())
                    .or_default()
                    .push(crate::assumed::Premise::declared(premise));
            }
        }
    }

    /// A PASS needs a decision of its own rule. Each other verdict needs its explanation.
    pub(super) fn add(
        &mut self,
        outcome: &Outcome,
        model: &Model,
        hold: Option<&Reason>,
        gaps: &mut BTreeMap<String, Reason>,
    ) -> Result<(), BuildError> {
        let id = outcome.rule().to_owned();
        if !self.seen.insert(id.clone()) {
            return Err(BuildError::DuplicateRule { rule: id });
        }
        let count = outcome.violations().len();
        let verdict = match outcome.decision() {
            None if model.declares(&id) => RuleVerdict::Declaration,
            None => return Err(BuildError::ForeignDeclaration { rule: id }),
            Some(decision) => match (decision.verdict(), decision.reason()) {
                (_, Some(reason @ Reason::Unsupported(_))) => {
                    gaps.insert(id, reason.clone());
                    return Ok(());
                }
                (ModelVerdict::Pass(_), _) if !decision.passes(model, &id) => {
                    return Err(BuildError::ForeignPass { rule: id });
                }
                // AD-379: a root rule of a mounted tree never passes.
                (ModelVerdict::Pass(_), _) => match hold {
                    Some(reason) => {
                        gaps.insert(id, reason.clone());
                        return Ok(());
                    }
                    None => {
                        if let Some(why) = crate::beyond::reason(model) {
                            self.beyond.insert(id.clone(), why);
                        }
                        let premises = crate::assumed::of(model, &id);
                        if !premises.is_empty() {
                            self.premises.insert(id.clone(), premises);
                        }
                        RuleVerdict::Pass
                    }
                },
                (ModelVerdict::Fail, _) => RuleVerdict::Fail,
                (ModelVerdict::Unknown, reason) => {
                    let reason = reason.ok_or_else(|| {
                        BuildError::Unexplained(vec![Unexplained::UnknownWithoutRow])
                    })?;
                    self.unknown(&id, reason)?;
                    RuleVerdict::Unknown
                }
            },
        };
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
        self.decisions.push((id, outcome.decision().cloned()));
        Ok(())
    }

    /// The mandatory row reads the linked scan even when another rule has no scope proof.
    pub(super) fn fixed_runtime_load(
        &mut self,
        rule: Option<FixedRuntimeLoadRule>,
        models: Result<&ModelTree, &Reason>,
        hold: Option<&str>,
    ) -> Result<Option<RuleVerdict>, BuildError> {
        let Some(rule) = rule else { return Ok(None) };
        let id = rule.id();
        if !self.seen.insert(id.clone()) {
            return Err(BuildError::DuplicateRule { rule: id });
        }
        let (decision, loads) = archkeel_eval::fixed_runtime_load(models, &rule);
        self.explain.built_in(&id, FixedRuntimeLoadRule::KIND);
        let verdict = match decision.verdict() {
            ModelVerdict::Pass(_) if models.is_ok_and(|tree| decision.passes(tree.root(), &id)) => {
                match hold {
                    None => RuleVerdict::Pass,
                    Some(why) => {
                        self.unknown(&id, &Cause::ContractHold(why.to_owned()).into())?;
                        RuleVerdict::Unknown
                    }
                }
            }
            ModelVerdict::Pass(_) => return Err(BuildError::ForeignPass { rule: id }),
            ModelVerdict::Fail => {
                self.violations.insert(id.clone(), loads.len());
                self.details.insert(
                    id.clone(),
                    loads
                        .iter()
                        .map(ViolationDetail::fixed_runtime_load)
                        .collect(),
                );
                RuleVerdict::Fail
            }
            ModelVerdict::Unknown => {
                let reason = decision
                    .reason()
                    .ok_or_else(|| BuildError::Unexplained(vec![Unexplained::UnknownWithoutRow]))?;
                self.unknown(&id, reason)?;
                RuleVerdict::Unknown
            }
        };
        self.rules
            .insert(id.clone(), (FixedRuntimeLoadRule::KIND.to_owned(), verdict));
        if let Ok(tree) = models {
            let root = tree.root();
            self.link_windows(&id, root, Model::runtime_load_windows(root));
        }
        Ok(Some(verdict))
    }

    pub(super) fn windows_accepted(
        &mut self,
        rule: &FixedRuntimeLoadRule,
        models: Result<&ModelTree, &Reason>,
        hold: Option<&str>,
    ) -> Result<(), BuildError> {
        let id = rule.windows_id();
        if !self.seen.insert(id.clone()) {
            return Err(BuildError::DuplicateRule { rule: id });
        }
        let kind = FixedRuntimeLoadRule::WINDOWS_KIND;
        self.explain.built_in(&id, kind);
        let decision = match archkeel_eval::windows_accepted(models, rule) {
            Ok(archkeel_eval::Inventory {
                decision,
                findings,
                complete,
            }) => {
                let tree = models
                    .map_err(|_| BuildError::Unexplained(vec![Unexplained::UnknownWithoutRow]))?;
                self.window_inventory.insert(
                    id.clone(),
                    InventoryCoverage {
                        count: findings.len(),
                        complete,
                    },
                );
                let open: Vec<_> = findings
                    .iter()
                    .filter(|window| window.approval.is_none())
                    .map(ViolationDetail::unapproved_window)
                    .collect();
                if !open.is_empty() {
                    self.violations.insert(id.clone(), open.len());
                    self.details.insert(id.clone(), open);
                }
                self.window_inventory(&id, tree.root().window_pattern_inventory(), findings);
                decision
            }
            Err(decision) => *decision,
        };
        let verdict = match (decision.verdict(), decision.reason(), hold) {
            (ModelVerdict::Pass(_), _, _)
                if !models.is_ok_and(|tree| decision.passes(tree.root(), &id)) =>
            {
                return Err(BuildError::ForeignPass { rule: id });
            }
            (ModelVerdict::Pass(_), _, None) => RuleVerdict::Pass,
            (ModelVerdict::Pass(_), _, Some(why)) => {
                self.unknown(&id, &Cause::ContractHold(why.to_owned()).into())?;
                RuleVerdict::Unknown
            }
            (ModelVerdict::Unknown, Some(why), _) => {
                self.unknown(&id, why)?;
                RuleVerdict::Unknown
            }
            (ModelVerdict::Fail, _, _) => RuleVerdict::Fail,
            _ => {
                return Err(BuildError::Unexplained(vec![
                    Unexplained::UnknownWithoutRow,
                ]))
            }
        };
        self.rules.insert(id.clone(), (kind.to_owned(), verdict));
        if let Ok(tree) = models {
            self.page_inventory_premises(&id, tree.root());
        }
        Ok(())
    }

    /// A rule that the model decided PASS and that rests on a premise is a CONDITIONAL PASS. The
    /// result is made by `eval` (AD-2260 rule 13); a FAIL or an UNKNOWN row is never softened.
    pub(super) fn apply_premises(&mut self) {
        for (id, (_, verdict)) in &mut self.rules {
            if *verdict != RuleVerdict::Pass {
                continue;
            }
            let premises = self
                .premises
                .get(id)
                .map_or(0, |rows| rows.iter().filter(|row| row.qualifies()).count());
            *verdict = super::status::qualify(premises);
        }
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
        decided: Option<&ModelTree>,
        run: Option<&Reason>,
        gaps: &mut BTreeMap<String, Reason>,
    ) -> Result<bool, BuildError> {
        let Some((id, target)) = target else {
            return Ok(false);
        };
        if !self.seen.insert(id.clone()) {
            return Err(BuildError::DuplicateRule { rule: id });
        }
        let Some(tree) = decided else {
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
        let outcome = match target {
            UmlTarget::Gap(gap) => UmlOutcome::Unknown(gap),
            UmlTarget::Compare(found) => archkeel_model::compare_uml_tree(tree, &found, &id),
        };
        let verdict = match outcome {
            UmlOutcome::Pass(decision) if decision.passes(tree.root(), &id) => RuleVerdict::Pass,
            UmlOutcome::Pass(_) => {
                return Err(BuildError::Unexplained(vec![
                    Unexplained::UnknownWithoutRow,
                ]))
            }
            UmlOutcome::Fail(diffs) => {
                self.violations.insert(id.clone(), diffs.len());
                self.details
                    .insert(id.clone(), diffs.iter().map(ViolationDetail::uml).collect());
                RuleVerdict::Fail
            }
            UmlOutcome::Unknown(gap) => {
                let reason = Reason::Uml(gap);
                self.explained.insert(id.clone(), reason.to_string());
                self.unknown_kinds
                    .insert(id.clone(), WhyUnknown::of(&reason));
                self.causes.insert(id.clone(), reason);
                RuleVerdict::Unknown
            }
        };
        self.rules
            .insert(id.clone(), ("uml_target".to_owned(), verdict));
        self.link_windows(&id, tree.root(), tree.root().uml_edge_windows());
        self.approved_inventory(&id, tree.root());
        Ok(true)
    }
}

pub(super) fn fits(verdict: RuleVerdict, count: usize, id: &str) -> Result<(), BuildError> {
    match (verdict, count) {
        (RuleVerdict::Fail, 0) => Err(BuildError::Unexplained(vec![
            Unexplained::FailWithoutViolation,
        ])),
        (RuleVerdict::Fail, _)
        | (
            RuleVerdict::Pass
            | RuleVerdict::ConditionalPass
            | RuleVerdict::Unknown
            | RuleVerdict::Declaration,
            0,
        ) => Ok(()),
        (
            RuleVerdict::Pass
            | RuleVerdict::ConditionalPass
            | RuleVerdict::Unknown
            | RuleVerdict::Declaration,
            _,
        ) => Err(BuildError::ReasonMismatch {
            rule: id.to_owned(),
        }),
    }
}
