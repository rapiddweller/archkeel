// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The result and evidence of one UML comparison.

use archkeel_model::AbsentSymbol;

/// One difference between the UML target and the observed facts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UmlDiff {
    /// The id of the target entity or relationship.
    pub subject: String,
    /// The observed entity or edge that differs.
    pub fact: String,
    /// The reason that the observation differs.
    pub cause: &'static str,
    /// The evidence locations of the difference.
    pub evidence: Vec<String>,
}

pub(super) enum Assessed {
    Pass,
    Fail(UmlDiff),
    Unknown(String),
    Absent(AbsentSymbol),
}
