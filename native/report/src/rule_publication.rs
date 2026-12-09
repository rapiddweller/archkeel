// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Join published rule rows without reading a serialized frame.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::head::RuleVerdict;
use crate::run_scope::{RuleHold, ScopeHolds};
use crate::violation_detail::ViolationDetail;
use crate::why::WhyUnknown;
use archkeel_eval::{RejectedApproval, WindowApprovals, WindowDecision};
use archkeel_model::{Model, Window, WindowComponent};

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub(crate) struct PublishedWindow {
    #[serde(flatten)]
    pub(crate) observed: Window,
    pub(crate) component: ComponentAssignment,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) approval: Option<WindowDecision>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    rejected_approvals: Vec<RejectedApproval>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum ComponentAssignment {
    Assigned {
        component_id: String,
        contract_digest: String,
        module_fact_id: String,
        evidence: String,
    },
    Unresolved,
}

impl PublishedWindow {
    pub(crate) fn approval(&self) -> Option<&WindowDecision> {
        self.approval.as_ref()
    }

    pub(crate) fn of(observed: Window, model: &Model, approvals: &WindowApprovals) -> Self {
        let component = match model.window_component(&observed) {
            WindowComponent::Assigned {
                component_id,
                module_fact_id,
                evidence,
            } => ComponentAssignment::Assigned {
                component_id: component_id.to_owned(),
                contract_digest: model.contract().digest().as_text().to_owned(),
                module_fact_id: module_fact_id.to_owned(),
                evidence: evidence.to_owned(),
            },
            WindowComponent::Unresolved => ComponentAssignment::Unresolved,
        };
        let approval = approvals.get(&observed.id).cloned();
        let rejected_approvals = approvals.rejected(&observed.id).to_vec();
        Self {
            observed,
            component,
            approval,
            rejected_approvals,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub(crate) struct InventoryCoverage {
    pub(crate) count: usize,
    pub(crate) complete: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub(crate) struct RuleWindows {
    pub(crate) count: usize,
    pub(crate) ids: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub(crate) struct PatternCoverage {
    pub(crate) expected: usize,
    pub(crate) accepted: RuleWindows,
}

/// The published verdict and evidence rows indexed by rule ID.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct RulePublication {
    #[serde(skip)]
    pub(crate) declared_rules: BTreeSet<String>,
    #[serde(skip)]
    pub(crate) builtin_checks: BTreeSet<String>,
    pub(crate) rules: BTreeMap<String, (String, RuleVerdict)>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) windows: BTreeMap<String, Vec<PublishedWindow>>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) window_inventory: BTreeMap<String, InventoryCoverage>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) rule_windows: BTreeMap<String, RuleWindows>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) rule_holds: BTreeMap<String, Vec<RuleHold>>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) window_patterns: BTreeMap<String, BTreeMap<String, PatternCoverage>>,
    pub(crate) explained: BTreeMap<String, String>,
    pub(crate) violations: BTreeMap<String, usize>,
    pub(crate) details: BTreeMap<String, Vec<ViolationDetail>>,
    pub(crate) unknown_kinds: BTreeMap<String, WhyUnknown>,
    pub(crate) beyond: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) scope_holds: BTreeMap<String, ScopeHolds>,
    #[serde(flatten)]
    pub(crate) premises: crate::assumed::Premises,
}

impl RulePublication {
    /// The rule IDs of a part.
    pub fn rule_ids(&self) -> impl Iterator<Item = &String> {
        self.rules.keys()
    }

    /// Eval supplied an explanation for a rule that it could not decide.
    pub fn has_explanation(&self) -> bool {
        !self.explained.is_empty()
    }
}
