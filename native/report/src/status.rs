// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The engine frame status rule and its unexplained outcomes.

use crate::head::Status;
use archkeel_eval::Conformity;
use std::fmt;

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

/// The status rule of AD-361 point 4 over the inputs of the engine ruling (AD-388). The order of
/// the four results is `Conformity::fold` (AD-2260 rule 9): the one place that aggregates.
pub(crate) fn run_status(
    target: bool,
    failed: bool,
    complete: bool,
    open: bool,
    conditional: bool,
) -> Status {
    if !target {
        return Status::Unknown;
    }
    let found = [
        failed.then_some(Conformity::Fail),
        (!complete || open).then_some(Conformity::Unknown),
        conditional.then_some(Conformity::ConditionalPass),
    ];
    Conformity::fold(found.into_iter().flatten()).into()
}

/// The status of a system from the statuses of its parts (AD-616), by the same rule: a part that
/// FAILs is a violation row, a part without a result is an incomplete observation, an UNKNOWN part
/// is an open rule and a CONDITIONAL PASS part makes the system conditional. A system without a
/// part has no Target.
pub fn system_status(parts: &[Option<Status>]) -> Status {
    let has = |wanted: Status| parts.contains(&Some(wanted));
    let complete = parts.iter().all(Option::is_some);
    run_status(
        !parts.is_empty(),
        has(Status::Fail),
        complete,
        has(Status::Unknown),
        has(Status::ConditionalPass),
    )
}

/// A status without the row that explains it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unexplained {
    /// FAIL without a violation row.
    FailWithoutViolation,
    /// UNKNOWN without an explanation.
    UnknownWithoutRow,
}

impl fmt::Display for Unexplained {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Unexplained::FailWithoutViolation => "status FAIL has no violation row",
            Unexplained::UnknownWithoutRow => "status UNKNOWN has no row that explains it",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{run_status, system_status, Status};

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
    fn a_system_takes_the_strongest_claim_of_its_parts() {
        let part = |status| Some(status);
        let all = [part(Status::Pass), part(Status::ConditionalPass)];
        assert_eq!(system_status(&all), Status::ConditionalPass);
        let open = [part(Status::ConditionalPass), part(Status::Unknown)];
        assert_eq!(system_status(&open), Status::Unknown);
        let failed = [part(Status::Unknown), part(Status::Fail), None];
        assert_eq!(system_status(&failed), Status::Fail);
        assert_eq!(system_status(&[part(Status::Pass), None]), Status::Unknown);
    }
}
