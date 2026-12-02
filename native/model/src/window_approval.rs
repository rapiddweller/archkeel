// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The contract decision for a runtime window group (AD-1810).

use archkeel_contract::DecidedBy;
use serde::Serialize;

/// The approved contract decision that a finding or a passing row uses.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct WindowDecision {
    /// The premise of the decision.
    pub premise_id: String,
    /// The role that made the decision.
    #[schemars(with = "String")]
    pub decided_by: DecidedBy,
    /// The role of the author.
    #[schemars(with = "String")]
    pub authored_by: DecidedBy,
    /// The person or agent role that approved the decision.
    pub approved_by: String,
    /// The ID of the pattern that accepted the site.
    pub(crate) pattern_id: String,
    /// The reviewed runtime key.
    pub(crate) runtime_site: archkeel_facts::data::RuntimeSite,
    /// The kind of the reviewed runtime operation.
    pub(crate) site_kind: archkeel_facts::data::RuntimeSiteKind,
    /// The number of current sites with the reviewed key.
    pub(crate) match_count: u32,
}

pub(crate) enum Decision {
    Approved(WindowDecision),
    Open,
}
