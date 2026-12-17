// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The stable key of a reason (AD-546).
//!
//! A baseline accepts an UNKNOWN by WHAT it is: a kind, a subject and a reason. The display text
//! of a `Reason` is not that: it can hold a count, a position or a pointer that moves with an
//! unrelated edit. This module writes the key from the typed values.
//!
//! Each match lists every variant and has no wildcard: a new reason does not compile here until
//! its key is decided. A key never holds a line, an evidence id, a digest or a sum of other
//! entries. A number is allowed only as the multiplicity of an entry that no other entry counts.

#![deny(
    clippy::wildcard_enum_match_arm,
    clippy::match_wildcard_for_single_variants
)]

use crate::causes::Cause;
use crate::reason::{Reason, Unsupported};
use archkeel_facts::reason::GapKind;

/// The `GapKind` word of the gap that a reason makes in the frame (AD-546). The shell reads the
/// word and does not infer it from the text. A part that has no word of its own in the shell is
/// `other`, as it was when the shell read the text.
pub fn gap_kind(reason: &Reason) -> GapKind {
    match reason {
        Reason::Unsupported(part) => unsupported_kind(part),
        Reason::MissingInput(_) => GapKind::ReplyRefused,
        Reason::MissingSource(_) => GapKind::MissingSource,
        Reason::Hygiene(found) => found.code(),
        Reason::NotComplete(Cause::InputHold(kind, _)) => *kind,
        Reason::TooManyRows(_)
        | Reason::Interface(_)
        | Reason::Incomplete(_)
        | Reason::NoSubjects
        | Reason::UncitedChild(_)
        | Reason::Refused(_)
        | Reason::NotComplete(_)
        | Reason::Uml(_) => GapKind::Other,
    }
}

fn unsupported_kind(part: &Unsupported) -> GapKind {
    match part {
        Unsupported::ScopeProof(_) => GapKind::ScopeProof,
        Unsupported::Rule(_) => GapKind::RuleKindNotPorted,
        Unsupported::Report => GapKind::Other,
        Unsupported::NoRules => GapKind::NoDecidedRule,
        Unsupported::Hygiene(_) => GapKind::ContractHygieneNotPorted,
        Unsupported::HygieneInput => GapKind::ContractHygieneNotRead,
    }
}

#[cfg(test)]
pub(crate) use stable_key::stable;

#[cfg(test)]
#[path = "../tests/unit/reason_key_stable_key.rs"]
mod stable_key;

#[cfg(test)]
#[path = "../tests/unit/reason_key_tests.rs"]
mod tests;
