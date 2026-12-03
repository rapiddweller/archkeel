// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Decide runs and systems from the results of their rules and parts.

use archkeel_model::{ModelTree, Reason};

use crate::decide::{Conformity, Outcome, RuleResult};
use crate::run_proof::{pass_run, RunGap, RunPass};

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
pub fn run_scope(models: Result<&ModelTree, &Reason>) -> (RunScope, Vec<Reason>, bool) {
    let models = match models {
        Ok(models) => models,
        Err(reason) => return (RunScope::Open(reason.clone()), vec![reason.clone()], false),
    };
    let mut holds = Vec::new();
    let mut accounted = true;
    for model in models.models() {
        let (reasons, all) = model.run_causes();
        holds.extend(reasons);
        accounted &= all;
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
    observation: Conformity,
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
        self.observation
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

/// Decide a run. A passing result requires a proof from the observed model.
pub fn decide_run<'a>(
    outcomes: impl IntoIterator<Item = &'a Outcome>,
    supplemental: impl IntoIterator<Item = &'a RuleResult>,
    models: Option<&ModelTree>,
    scope: &RunScope,
    unsupported: bool,
) -> Result<RunOutcome, Option<RunGap>> {
    let complete = matches!(scope, RunScope::Complete);
    let outcomes: Vec<_> = outcomes.into_iter().collect();
    let rules = outcomes
        .iter()
        .map(|outcome| outcome.result())
        .chain(supplemental)
        .map(RuleResult::conformity);
    let status = run_verdict(rules, complete, unsupported);
    let pass = match status {
        Conformity::Pass | Conformity::ConditionalPass => {
            let decisions = outcomes.iter().map(|outcome| outcome.decision());
            Some(pass_run(models.ok_or(None)?, decisions).map_err(Some)?)
        }
        Conformity::Unknown | Conformity::Fail => None,
    };
    let observation = if complete {
        Conformity::Pass
    } else {
        Conformity::Unknown
    };
    Ok(RunOutcome {
        status,
        pass,
        observation,
    })
}

/// The verdict and coverage of a system, with each part's verdict in input order.
#[derive(Debug, PartialEq, Eq)]
pub struct SystemOutcome<T> {
    /// The strongest finding among the parts.
    pub status: Conformity,
    /// The verdict of each part. An unread verdict is UNKNOWN.
    pub parts: Vec<Conformity>,
    /// The first open scope, or complete if every part has complete scope.
    /// `None` means no part reports an open scope and at least one scope is unavailable.
    pub scope: Option<Result<(), T>>,
}

/// Decide a system from each part's verdict and scope, independently.
pub fn decide_system<T>(
    parts: impl IntoIterator<Item = (Option<Conformity>, Option<Result<(), T>>)>,
) -> SystemOutcome<T> {
    let mut verdicts = Vec::new();
    let mut scope_complete = true;
    let mut open = None;
    for (status, scope) in parts {
        verdicts.push(status.unwrap_or(Conformity::Unknown));
        scope_complete &= matches!(scope, Some(Ok(())));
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
    fn a_run_takes_the_strongest_finding() {
        assert_eq!(run_verdict([Fail], false, true), Fail);
        assert_eq!(run_verdict([ConditionalPass], false, false), Unknown);
        assert_eq!(run_verdict([Pass], true, true), Unknown);
        assert_eq!(
            run_verdict([Pass, ConditionalPass], true, false),
            ConditionalPass
        );
        assert_eq!(run_verdict([Pass], true, false), Pass);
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
    }
}
