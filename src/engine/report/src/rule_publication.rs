// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Join published rule rows without reading a serialized frame.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::head::Status;
use crate::run_scope::{RuleHold, ScopeHolds};
use crate::violation_detail::ViolationDetail;
use crate::why::WhyUnknown;
use archkeel_eval::{
    AccessDecision, AccessVerdict, RejectedApproval, WindowApprovals, WindowDecision,
};
use archkeel_model::{Model, Window, WindowComponent};

#[derive(Clone, Debug, PartialEq, Eq, ::serde::Serialize, ::schemars::JsonSchema)]
pub(crate) struct PublishedWindow {
    #[serde(flatten)]
    pub(crate) observed: Window,
    pub(crate) component: ComponentAssignment,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) approval: Option<WindowDecision>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    rejected_approvals: Vec<RejectedApproval>,
}

#[derive(Clone, Debug, PartialEq, Eq, ::serde::Serialize, ::schemars::JsonSchema)]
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

#[derive(Clone, Debug, PartialEq, Eq, ::serde::Serialize, ::schemars::JsonSchema)]
pub(crate) struct InventoryCoverage {
    pub(crate) count: usize,
    pub(crate) complete: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) observations: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) class_drafts: Vec<archkeel_eval::ClassDraft>,
}

#[derive(Clone, Debug, PartialEq, Eq, ::serde::Serialize, ::schemars::JsonSchema)]
pub(crate) struct RuleWindows {
    pub(crate) count: usize,
    pub(crate) ids: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, ::serde::Serialize, ::schemars::JsonSchema)]
pub(crate) struct PatternCoverage {
    pub(crate) expected: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) delta: Option<archkeel_eval::ClassDelta>,
    pub(crate) accepted: RuleWindows,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ::schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum AccessConformanceVerdict {
    Covered,
    Undecided,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, ::schemars::JsonSchema)]
pub(crate) struct AccessConformanceRow {
    pub(crate) rule: String,
    pub(crate) verdict: AccessConformanceVerdict,
    pub(crate) fact_id: Option<String>,
    pub(crate) evidence: Vec<String>,
    pub(crate) source_component: String,
    pub(crate) target_component: String,
    pub(crate) observed_binding: Option<String>,
    pub(crate) contract_declaration: Option<String>,
    pub(crate) granted_operation: Option<String>,
    pub(crate) reason: Option<String>,
}

impl AccessConformanceRow {
    pub(crate) fn of(decision: &AccessDecision) -> Self {
        Self {
            rule: decision.rule.clone(),
            verdict: match decision.verdict {
                AccessVerdict::Covered => AccessConformanceVerdict::Covered,
                AccessVerdict::Undecided => AccessConformanceVerdict::Undecided,
            },
            fact_id: decision.fact_id.clone(),
            evidence: decision.evidence.clone(),
            source_component: decision.source_component.clone(),
            target_component: decision.target_component.clone(),
            observed_binding: decision.observed_binding.clone(),
            contract_declaration: decision.contract_declaration.clone(),
            granted_operation: decision.granted_operation.clone(),
            reason: decision.reason.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, ::schemars::JsonSchema)]
pub(crate) struct Engineering {
    #[serde(skip_serializing_if = "Option::is_none")]
    effect: Option<archkeel_contract::RuleEffect>,
    complete: bool,
    /// The files that the rule selected and read. Zero hits mean something only beside this count.
    #[serde(skip_serializing_if = "Option::is_none")]
    files: Option<FileCount>,
    holds: Vec<RuleHold>,
    pub(crate) sites: Vec<ViolationDetail>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, ::schemars::JsonSchema)]
pub(crate) struct FileCount {
    selected: usize,
    read: usize,
    /// Read files by owning component.
    by_component: BTreeMap<String, usize>,
    /// Read files without one owning component. `read` is `by_component` plus this number.
    unattributed: usize,
}

impl Engineering {
    pub(crate) fn publish(
        inventory: Result<&[archkeel_eval::EngineeringObservation<'_>], &archkeel_model::Reason>,
        model: Option<&Model>,
    ) -> (BTreeMap<String, Self>, Option<RuleHold>) {
        match inventory {
            Ok(groups) => (
                groups
                    .iter()
                    .map(|group| (group.id.to_owned(), Self::of(group, model)))
                    .collect(),
                None,
            ),
            Err(reason) => (BTreeMap::new(), Some(RuleHold::of(reason))),
        }
    }

    fn of(group: &archkeel_eval::EngineeringObservation<'_>, model: Option<&Model>) -> Self {
        Self {
            effect: group.effect,
            complete: group.complete(),
            files: group.coverage.as_ref().map(|files| FileCount {
                selected: files.selected,
                read: files.read,
                by_component: files.by_component.clone(),
                unattributed: files.unattributed,
            }),
            holds: group.holds.iter().map(RuleHold::of).collect(),
            sites: group
                .sites
                .iter()
                .map(|site| {
                    ViolationDetail::observed_fact(
                        vec![site.id.clone()],
                        site.owner.clone(),
                        None,
                        "observed construct",
                        &site.evidence,
                    )
                })
                .chain(
                    group
                        .findings
                        .iter()
                        .map(|row| ViolationDetail::of(row, model)),
                )
                .collect(),
        }
    }
}

/// The published verdict and evidence rows indexed by rule ID.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, ::schemars::JsonSchema)]
pub(crate) struct RulePublication {
    #[serde(skip)]
    pub(crate) contract_mode: Option<archkeel_contract::ContractMode>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) engineering: BTreeMap<String, Engineering>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) engineering_unavailable: Option<RuleHold>,
    #[serde(skip)]
    pub(crate) declared_rules: BTreeSet<String>,
    #[serde(skip)]
    pub(crate) builtin_checks: BTreeSet<String>,
    #[serde(skip)]
    pub(crate) access_decisions: Vec<AccessConformanceRow>,
    pub(crate) rules: BTreeMap<String, (String, Status)>,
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
