// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Decide runs and systems from the results of their rules and parts.

use std::collections::BTreeMap;

use archkeel_model::{Cause, Model, ModelTree, Reason};

use crate::builtin::{Inventory, RuntimeLoad};
use crate::decide::{Conformity, Outcome, RuleResult};
use crate::run_proof::{pass_run, RunGap, RunPass};
use crate::uml::UmlResult;
use crate::window_approval::WindowApprovals;

/// Whether the model covers the run, with the first reason when it does not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunScope {
    /// There is evidence for the whole scope.
    Complete,
    /// A reason holds the scope open.
    Open(Reason),
}

impl schemars::JsonSchema for RunScope {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> std::borrow::Cow<'static, str> {
        "RunScope".into()
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        String::json_schema(generator)
    }
}

impl serde::Serialize for RunScope {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            RunScope::Complete => serializer.serialize_str("complete"),
            RunScope::Open(reason) => serializer.collect_str(reason),
        }
    }
}

/// Decide run scope and give its hold reasons and whether they account for every gap.
fn run_scope(
    models: Result<&ModelTree, &Reason>,
    test_scope: Option<&Reason>,
    rows: &RunRows<'_>,
) -> (RunScope, Vec<Reason>, bool) {
    let models = match models {
        Ok(models) => models,
        Err(reason) => {
            let mut holds = vec![reason.clone()];
            holds.extend(test_scope.filter(|test| *test != reason).cloned());
            return (RunScope::Open(reason.clone()), holds, false);
        }
    };
    let mut holds: Vec<_> = test_scope.into_iter().cloned().collect();
    let mut accounted = true;
    for model in models.models() {
        let Some((reasons, all)) = rows.coverage.get(&model.serial()) else {
            holds.push(Cause::Receipt("the verification did not evaluate this scope").into());
            accounted = false;
            continue;
        };
        let applicable = rows.approvals.get(&model.serial());
        holds.extend(
            reasons
                .iter()
                .filter(|reason| {
                    let Reason::NotComplete(Cause::ScopedGaps(scoped)) = reason else {
                        return true;
                    };
                    applicable.is_none_or(|approved| {
                        scoped.ids().iter().any(|id| approved.get(id).is_none())
                    })
                })
                .cloned(),
        );
        accounted &= *all;
    }
    let scope = holds
        .first()
        .map_or(RunScope::Complete, |reason| RunScope::Open(reason.clone()));
    (scope, holds, accounted)
}

/// The verdict and scope of one run, with its proof when it passes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunOutcome {
    status: Conformity,
    pass: Option<RunPass>,
    scope: RunScope,
    holds: Vec<Reason>,
    holds_complete: bool,
}

impl RunOutcome {
    /// The verdict of the run.
    pub fn status(&self) -> Conformity {
        self.status
    }

    /// The scope proof of a passing run.
    pub fn pass(&self) -> Option<&RunPass> {
        self.pass.as_ref()
    }

    /// The coverage verdict, independent of rule violations.
    pub fn observation(&self) -> Conformity {
        match self.scope {
            RunScope::Complete => Conformity::Pass,
            RunScope::Open(_) => Conformity::Unknown,
        }
    }

    /// The scope of the run and its first hold, if open.
    pub fn scope(&self) -> &RunScope {
        &self.scope
    }

    /// The scope holds and whether they account for every gap.
    pub fn scope_holds(&self) -> (&[Reason], bool) {
        (&self.holds, self.holds_complete)
    }
}

fn run_verdict(
    rules: impl IntoIterator<Item = Conformity>,
    complete: bool,
    unsupported: bool,
) -> Conformity {
    Conformity::fold(
        rules
            .into_iter()
            .chain((!complete || unsupported).then_some(Conformity::Unknown)),
    )
}

/// The rule results that the core collects for the run decision.
pub struct RunRows<'m> {
    /// The outcomes of each model of the tree: root first, then each mount.
    pub rules: Vec<(&'m Model, Vec<Outcome>)>,
    /// The result of the UML comparison, or the gap that prevented it.
    pub uml: Option<(String, Result<UmlResult, Reason>)>,
    /// The window inventory and fixed runtime load decisions.
    pub builtins: Option<(Inventory, RuntimeLoad<'m>)>,
    /// The window approval judgments, keyed by their model serial within this run.
    pub approvals: BTreeMap<u64, WindowApprovals>,
    pub(crate) coverage: BTreeMap<u64, (Vec<Reason>, bool)>,
}

/// One run verdict bound to the exact rule results that eval aggregated.
pub struct Evaluated<'m> {
    rows: RunRows<'m>,
    run: RunOutcome,
}

impl<'m> Evaluated<'m> {
    /// Give the presenter the finished results together.
    pub fn into_parts(self) -> (RunRows<'m>, RunOutcome) {
        (self.rows, self.run)
    }
}

/// Decide a run and keep the rule results that supplied its verdict. A PASS requires a proof
/// from the observed model.
pub fn decide_run<'m>(
    rows: RunRows<'m>,
    models: Result<&ModelTree, &Reason>,
    contract_gap: bool,
    named_checks: &BTreeMap<String, Reason>,
    test_scope: Option<&Reason>,
) -> Result<Evaluated<'m>, Option<RunGap>> {
    let (scope, holds, holds_complete) = run_scope(models, test_scope, &rows);
    let complete = matches!(scope, RunScope::Complete);
    let outcomes = || rows.rules.iter().flat_map(|(_, outcomes)| outcomes);
    let uml = rows.uml.iter().map(|(_, outcome)| {
        outcome
            .as_ref()
            .map_or(Conformity::Unknown, |outcome| outcome.result.conformity())
    });
    let builtins = rows
        .builtins
        .iter()
        .flat_map(|(inventory, load)| [&inventory.result, &load.result])
        .map(RuleResult::conformity);
    let rules = outcomes()
        .map(Outcome::result)
        .map(RuleResult::conformity)
        .chain(uml)
        .chain(builtins);
    let status = run_verdict(rules, complete, contract_gap || !named_checks.is_empty());
    let pass = match status {
        Conformity::Pass | Conformity::ConditionalPass => {
            let decisions = outcomes().map(Outcome::decision);
            Some(pass_run(models.map_err(|_| None)?, decisions).map_err(Some)?)
        }
        Conformity::Unknown | Conformity::Fail => None,
    };
    let run = RunOutcome {
        status,
        pass,
        scope,
        holds,
        holds_complete,
    };
    Ok(Evaluated { rows, run })
}

/// The verdict and coverage of a system, with each part's verdict in input order.
#[derive(Debug, PartialEq, Eq)]
pub struct SystemOutcome<T> {
    /// The strongest finding among the parts.
    pub status: Conformity,
    /// The verdict of each part after checking its scope.
    pub parts: Vec<Conformity>,
    /// The first open scope, or complete if every part has complete scope.
    /// `None` means no part reports an open scope and at least one scope is unavailable.
    pub scope: Option<Result<(), T>>,
}

/// Decide a system from each part's verdict and scope. Only complete scope supports a pass.
pub fn decide_system<T>(
    parts: impl IntoIterator<Item = (Option<Conformity>, Option<Result<(), T>>)>,
) -> SystemOutcome<T> {
    let mut verdicts = Vec::new();
    let mut scope_complete = true;
    let mut open = None;
    for (status, scope) in parts {
        let reported = status.unwrap_or(Conformity::Unknown);
        let complete = matches!(scope, Some(Ok(())));
        verdicts.push(if complete {
            reported
        } else {
            reported.max(Conformity::Unknown)
        });
        scope_complete &= complete;
        if let Some(Err(reason)) = scope {
            open = open.or(Some(reason));
        }
    }
    SystemOutcome {
        status: verdicts
            .iter()
            .copied()
            .max()
            .unwrap_or(Conformity::Unknown),
        scope: open
            .map(Err)
            .or_else(|| (scope_complete && !verdicts.is_empty()).then_some(Ok(()))),
        parts: verdicts,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Conformity::*;

    #[test]
    fn a_missing_model_does_not_hide_a_test_scope_hold() {
        let missing = Reason::MissingInput(archkeel_model::Input::Reply);
        let test = Reason::NotComplete(Cause::Runtime);
        let rows = crate::evaluate_verification(Err(&missing), None, Some(&test), None, None);
        let (scope, holds, complete) = run_scope(Err(&missing), Some(&test), &rows);
        assert_eq!(scope, RunScope::Open(missing.clone()));
        assert_eq!(holds, [missing, test]);
        assert!(!complete);
    }

    #[test]
    fn a_run_takes_the_strongest_finding() {
        assert_eq!(run_verdict([Fail], false, true), Fail);
        assert_eq!(run_verdict([ConditionalPass], false, false), Unknown);
        assert_eq!(run_verdict([Pass], true, true), Unknown);
        assert_eq!(
            run_verdict([Pass, ConditionalPass], true, false),
            ConditionalPass
        );
        assert_eq!(run_verdict([Pass], true, false), Pass);
        let held = Reason::NoSubjects;
        let fail = crate::decide::hold_pass(crate::Decision::fail(), Some(&held));
        assert_eq!(Conformity::from(fail.verdict()), Fail);
        let unknown = crate::Decision::unknown(archkeel_model::Cause::Runtime.into());
        let unknown = crate::decide::hold_pass(unknown, Some(&held));
        assert_eq!(
            unknown.reason(),
            Some(&archkeel_model::Cause::Runtime.into())
        );
    }

    #[test]
    fn a_system_takes_the_strongest_finding_and_keeps_each_part() {
        assert_eq!(decide_system::<&str>([]).status, Unknown);
        assert_eq!(decide_system::<&str>([]).scope, None);
        assert_eq!(
            decide_system::<&str>([
                (Some(Pass), Some(Ok(()))),
                (Some(ConditionalPass), Some(Ok(())))
            ]),
            SystemOutcome {
                status: ConditionalPass,
                parts: vec![Pass, ConditionalPass],
                scope: Some(Ok(())),
            }
        );
        let unknown = decide_system::<&str>([(Some(Pass), Some(Ok(()))), (None, None)]);
        assert_eq!(unknown.status, Unknown);
        assert_eq!(unknown.scope, None);
        let fail = decide_system([(None, Some(Err("open"))), (Some(Fail), Some(Ok(())))]);
        assert_eq!(fail.status, Fail);
        assert_eq!(fail.parts, vec![Unknown, Fail]);
        assert_eq!(fail.scope, Some(Err("open")));
        for scope in [None, Some(Err("open"))] {
            for status in [Pass, ConditionalPass, Fail] {
                let expected = status.max(Unknown);
                let system = decide_system([(Some(status), scope)]);
                assert_eq!(system.status, expected);
                assert_eq!(system.parts, vec![expected]);
                assert_eq!(system.scope, scope);
            }
        }
    }
}
