// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Convert the evaluator's aggregate to the frame's status.

use crate::head::{RuleVerdict, Status};
use archkeel_eval::Conformity;

impl From<Conformity> for Status {
    fn from(result: Conformity) -> Status {
        match result {
            Conformity::Pass => Status::Pass,
            Conformity::ConditionalPass => Status::ConditionalPass,
            Conformity::Unknown => Status::Unknown,
            Conformity::Fail => Status::Fail,
        }
    }
}

impl From<Status> for Conformity {
    fn from(status: Status) -> Conformity {
        match status {
            Status::Pass => Conformity::Pass,
            Status::ConditionalPass => Conformity::ConditionalPass,
            Status::Unknown => Conformity::Unknown,
            Status::Fail => Conformity::Fail,
        }
    }
}

pub(super) fn qualify(approved_windows: usize) -> RuleVerdict {
    if Conformity::passing(approved_windows) == Conformity::ConditionalPass {
        RuleVerdict::ConditionalPass
    } else {
        RuleVerdict::Pass
    }
}

pub(super) fn run_status(
    target: bool,
    failed: bool,
    complete: bool,
    open: bool,
    conditional: bool,
) -> Status {
    if !target {
        return Status::Unknown;
    }
    Conformity::fold(
        [
            failed.then_some(Conformity::Fail),
            (!complete || open).then_some(Conformity::Unknown),
            conditional.then_some(Conformity::ConditionalPass),
        ]
        .into_iter()
        .flatten(),
    )
    .into()
}

#[cfg(test)]
mod tests {
    use super::{run_status, Status};
    use crate::system_status;

    #[test]
    fn status_needs_a_target_and_a_complete_closed_run_for_pass() {
        assert_eq!(run_status(false, true, true, false, false), Status::Unknown);
        assert_eq!(run_status(true, true, false, true, true), Status::Fail);
        assert_eq!(
            run_status(true, false, false, false, false),
            Status::Unknown
        );
        assert_eq!(run_status(true, false, true, true, true), Status::Unknown);
        assert_eq!(
            run_status(true, false, true, false, true),
            Status::ConditionalPass
        );
        assert_eq!(run_status(true, false, true, false, false), Status::Pass);
    }

    #[test]
    fn a_system_takes_the_strongest_finding_of_its_parts() {
        let part = |status| Some(status);
        assert_eq!(
            system_status(&[part(Status::Pass), part(Status::ConditionalPass)]),
            Status::ConditionalPass
        );
        assert_eq!(
            system_status(&[part(Status::ConditionalPass), part(Status::Unknown)]),
            Status::Unknown
        );
        assert_eq!(
            system_status(&[part(Status::Unknown), part(Status::Fail), None]),
            Status::Fail
        );
        assert_eq!(system_status(&[part(Status::Pass), None]), Status::Unknown);
    }
}
