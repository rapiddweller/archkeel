// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Decide runs and systems from the results of their rules and parts.

use archkeel_model::{Decision, ModelTree, RunGap, RunPass};

use crate::decide::Conformity;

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
    rules: impl IntoIterator<Item = Conformity>,
    decisions: impl IntoIterator<Item = &'a Decision>,
    models: Option<&ModelTree>,
    complete: bool,
    unsupported: bool,
) -> Result<RunOutcome, Option<RunGap>> {
    let status = run_verdict(rules, complete, unsupported);
    let pass = match status {
        Conformity::Pass | Conformity::ConditionalPass => Some(
            models
                .ok_or(None)?
                .pass_run(decisions.into_iter())
                .map_err(Some)?,
        ),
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

/// Decide a system and give the verdict of each part. An unread part is UNKNOWN.
pub fn decide_system(
    parts: impl IntoIterator<Item = Option<Conformity>>,
) -> (Conformity, Vec<Conformity>) {
    let parts: Vec<_> = parts
        .into_iter()
        .map(|part| part.unwrap_or(Conformity::Unknown))
        .collect();
    let system = parts.iter().copied().max().unwrap_or(Conformity::Unknown);
    (system, parts)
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
        assert_eq!(decide_system([]), (Unknown, vec![]));
        assert_eq!(
            decide_system([Some(Pass), Some(ConditionalPass)]),
            (ConditionalPass, vec![Pass, ConditionalPass])
        );
        assert_eq!(
            decide_system([Some(Pass), None]),
            (Unknown, vec![Pass, Unknown])
        );
        assert_eq!(
            decide_system([None, Some(Fail)]),
            (Fail, vec![Unknown, Fail])
        );
    }
}
