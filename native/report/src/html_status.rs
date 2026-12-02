// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The status that the frame states for the run. The page decides no verdict.

use serde::{Serialize, Serializer};

use super::frame::Frame;
use crate::head::Status;

/// A status shown by the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Shown {
    /// No violated place, no gap, and the run decides every rule.
    Pass,
    /// The run passes and a rule holds only under a premise (AD-2260 rule 9).
    Conditional,
    /// A gap holds it, or the run does not decide every rule.
    Unknown,
    /// A violated place lies inside.
    Fail,
}

impl Serialize for Shown {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.status().serialize(serializer)
    }
}

impl Shown {
    fn status(self) -> Status {
        match self {
            Shown::Pass => Status::Pass,
            Shown::Conditional => Status::ConditionalPass,
            Shown::Unknown => Status::Unknown,
            Shown::Fail => Status::Fail,
        }
    }

    /// The word of the status, as the frame writes it.
    pub(super) fn word(self) -> &'static str {
        match self {
            Shown::Conditional => "CONDITIONAL PASS",
            Shown::Pass | Shown::Unknown | Shown::Fail => self.status().wire(),
        }
    }

    /// The class word of the status in the design system.
    pub(super) fn class(self) -> &'static str {
        match self {
            Shown::Pass => "pass",
            Shown::Conditional => "conditional-pass",
            Shown::Unknown => "unknown",
            Shown::Fail => "fail",
        }
    }

    /// The status of the run as a badge shows it: a frame without a status is not decided.
    pub(super) fn of_run(status: Option<Status>) -> Shown {
        match status {
            Some(Status::Pass) => Shown::Pass,
            Some(Status::ConditionalPass) => Shown::Conditional,
            Some(Status::Fail) => Shown::Fail,
            Some(Status::Unknown) | None => Shown::Unknown,
        }
    }
}

/// The word of the run status in the heading and the title: `unavailable` without a status.
pub(super) fn run_word(status: Option<Status>) -> &'static str {
    match status {
        Some(status) => Shown::of_run(Some(status)).word(),
        None => "unavailable",
    }
}

/// The next step of a frame that states no status and no cause.
const NO_STATUS: &str =
    "The frame states no status and no cause. Run archkeel validate --verbose: it names the core and its reply.";

/// Why the run is open: the cause of the frame, or the next step when a frame without a status
/// names no cause either.
pub(super) fn cause(frame: &Frame) -> &str {
    match (frame.status, frame.cause.is_empty()) {
        (None, true) => NO_STATUS,
        (Some(_), _) | (None, false) => &frame.cause,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_run_word_preserves_missing_and_unknown_statuses() {
        assert_eq!(run_word(None), "unavailable");
        assert_eq!(run_word(Some(Status::Unknown)), "UNKNOWN");
    }
}
