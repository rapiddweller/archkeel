// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Premise kinds and their stable names.

use archkeel_contract::PremiseName;

/// What one premise is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PremiseKind {
    /// The declared reach of a trojan horse site; the subject is the site.
    TrojanHorseReach,
    /// A stated user outside the scan of a public item; the subject is `module:name`.
    ExternalUser,
    /// A closed runtime window; the subject is the premise ID.
    ApprovedWindow,
    /// A premise that the contract declares by name; the subject names what it covers.
    Declared(PremiseName),
}

/// The word of a premise kind in the frame.
pub fn kind_word(kind: PremiseKind) -> &'static str {
    match kind {
        PremiseKind::TrojanHorseReach => "trojan_horse_reach",
        PremiseKind::ExternalUser => "external_user",
        PremiseKind::ApprovedWindow => "approved_window",
        PremiseKind::Declared(name) => archkeel_contract::premise_word(name),
    }
}

/// One premise that the PASS of a rule rests on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UsedPremise {
    /// What the premise is.
    pub kind: PremiseKind,
    /// The site, the item or the scope that the premise covers.
    pub subject: String,
}

#[cfg(test)]
#[path = "../tests/unit/premises_tests.rs"]
mod tests;
