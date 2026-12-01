// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The `holds` part of the `explain` frame: what holds each rule, as plain data (AD-484). This
//! leaf imports nothing from `explain`.

use std::collections::BTreeMap;

use serde::Serialize;

use super::audit_rows::GapHolds;
use crate::why::WhyUnknown;

/// What kind of gap holds a rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(super) enum HoldKind {
    CoverageGaps,
    PairGaps,
    AllowedPairGaps,
    /// Gaps that state their effect, and the rule reads the effect (AD-564).
    ScopedGaps,
    UnknownImports,
    /// The imports of an `interface_boundary` rule that it could not decide (`interface`).
    InterfaceImports,
    /// The assessments of a UML target that the core cannot decide (`uml`).
    UmlAssessments,
    NoSourceFiles,
    /// Any other cause: the text of `explained` names it.
    Other,
}

/// The pair of a gap between two modules.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub(super) struct Pair {
    pub(super) source: String,
    pub(super) target: String,
    /// Why the pair holds an interface rule; absent for the other rules.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) origin: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) rust_dispatch: Option<archkeel_facts::data::DispatchHold>,
}

/// The gaps that hold one rule.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub(super) struct RuleHolds {
    pub(super) cause: WhyUnknown,
    pub(super) kind: HoldKind,
    /// The ids of the coverage gaps of the reply that hold the rule.
    pub(super) gaps: Vec<String>,
    /// The first module pairs that hold the rule (a pair is two modules with a gap between them).
    pub(super) pairs: Vec<Pair>,
    /// Held pairs or scoped gaps with compiler evidence, including those outside the sample.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) rust_dispatch_counts: BTreeMap<archkeel_facts::data::DispatchCause, usize>,
    /// The number of module pairs that hold the rule. A pair can have several gap records. A
    /// rule that no pair holds counts gap ids. `pairs` and `gaps` keep at most `held_per_rule`.
    pub(super) total: usize,
    /// True when `total` is larger than the lists that this frame keeps.
    pub(super) truncated: bool,
    /// The imports that the collector could not resolve and that no gap names.
    pub(super) unnamed_imports: usize,
    /// The number of held pairs of each origin, for an interface rule.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) origins: Vec<serde_json::Value>,
    /// The held imports of an interface rule, each with its stated cause.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) interface: Option<serde_json::Value>,
    /// The undecided assessments of a UML target rule, with the absent symbols and their causes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) uml: Option<serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub(super) struct Holds {
    pub(super) rules: BTreeMap<String, RuleHolds>,
    pub(super) gaps: Vec<GapHolds>,
    /// The number of coverage gaps of the reply.
    pub(super) gaps_total: usize,
    /// The number of coverage gaps that hold at least one rule.
    pub(super) gaps_holding: usize,
    pub(super) gaps_truncated: bool,
}
