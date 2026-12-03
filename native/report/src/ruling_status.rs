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

impl From<Conformity> for RuleVerdict {
    fn from(result: Conformity) -> RuleVerdict {
        match result {
            Conformity::Pass => RuleVerdict::Pass,
            Conformity::ConditionalPass => RuleVerdict::ConditionalPass,
            Conformity::Unknown => RuleVerdict::Unknown,
            Conformity::Fail => RuleVerdict::Fail,
        }
    }
}
