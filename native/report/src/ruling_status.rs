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

pub(super) fn rule_conformity(verdict: RuleVerdict) -> Option<Conformity> {
    match verdict {
        RuleVerdict::Pass => Some(Conformity::Pass),
        RuleVerdict::ConditionalPass => Some(Conformity::ConditionalPass),
        RuleVerdict::Fail => Some(Conformity::Fail),
        RuleVerdict::Unknown => Some(Conformity::Unknown),
        RuleVerdict::Declaration => None,
    }
}
