// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Wire input and output records of the published verification block.

use std::collections::BTreeMap;

use archkeel_eval::Conformity;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Default, Deserialize)]
pub(super) struct Parts {
    #[serde(default)]
    pub(super) contract_revision: Option<String>,
    #[serde(default)]
    pub(super) locations: BTreeMap<String, Place>,
    #[serde(default)]
    pub(super) gaps: Vec<ContractGap>,
    #[serde(default)]
    pub(super) collection_gaps: Vec<CollectionGap>,
    #[serde(default)]
    pub(super) coverage: Vec<Coverage>,
    #[serde(default)]
    pub(super) explain: Option<ExplainPart>,
    #[serde(default)]
    pub(super) rule_rationales: BTreeMap<String, String>,
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct ExplainPart {
    #[serde(default)]
    pub(super) audit: Option<AuditPart>,
    #[serde(default)]
    pub(super) cycles: BTreeMap<String, CyclesPart>,
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct CyclesPart {
    #[serde(default)]
    pub(super) items: Vec<CycleItem>,
}

#[derive(Debug, Deserialize)]
pub(super) struct CycleItem {
    pub(super) id: String,
    #[serde(default)]
    pub(super) path: Vec<CycleStepPart>,
}

#[derive(Debug, Deserialize)]
pub(super) struct CycleStepPart {
    #[serde(default)]
    pub(super) declared: Vec<DeclaredEdge>,
}

/// One possible import that a declaration supplies to a step of a cycle.
#[derive(Clone, Debug, Deserialize, Serialize, ::schemars::JsonSchema)]
pub(super) struct DeclaredEdge {
    pub(super) source: String,
    pub(super) target: String,
    pub(super) declaration: String,
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct AuditPart {
    #[serde(default)]
    pub(super) pages: Vec<Vec<AuditRow>>,
}

/// The row of the rule-blocker audit that already carries the first action to take.
#[derive(Debug, Deserialize)]
pub(super) struct AuditRow {
    pub(super) rule: String,
    #[serde(default)]
    pub(super) id: Option<String>,
    pub(super) first_action: String,
}

#[derive(Debug, Deserialize)]
pub(super) struct Place {
    pub(super) path: String,
    pub(super) line: i64,
    #[serde(default)]
    pub(super) end_line: Option<i64>,
    #[serde(default)]
    pub(super) column: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub(super) struct ContractGap {
    pub(super) kind: String,
    pub(super) subject: String,
    pub(super) reason: String,
    #[serde(default)]
    pub(super) action: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(super) struct CollectionGap {
    pub(super) id: String,
    pub(super) kind: String,
    pub(super) reason: String,
    #[serde(default)]
    pub(super) detail: Option<String>,
    #[serde(default)]
    pub(super) evidence: Vec<String>,
}

#[derive(Debug, Deserialize, Serialize, ::schemars::JsonSchema)]
pub(super) struct Coverage {
    part: Option<String>,
    states: Option<archkeel_facts::envelope::ScopeStates>,
    #[serde(skip_serializing)]
    #[schemars(skip)]
    pub(super) snapshot: Snapshot,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub(super) struct Snapshot {
    #[serde(default)]
    pub(super) git_head: Option<String>,
    #[serde(default)]
    pub(super) dirty: bool,
}

#[derive(Serialize, ::schemars::JsonSchema)]
pub(super) struct Revision {
    pub(super) git_head: Option<String>,
    pub(super) dirty: bool,
    pub(super) contract_revision: Option<String>,
}

#[derive(Default, Serialize, ::schemars::JsonSchema)]
pub(super) struct Counts {
    #[serde(rename = "PASS")]
    pub(super) pass: usize,
    #[serde(rename = "CONDITIONAL_PASS")]
    pub(super) conditional_pass: usize,
    #[serde(rename = "UNKNOWN")]
    pub(super) unknown: usize,
    #[serde(rename = "FAIL")]
    pub(super) fail: usize,
}

#[derive(Clone, Serialize, ::schemars::JsonSchema)]
pub(super) struct Located {
    pub(super) path: String,
    pub(super) line: i64,
    pub(super) column: Option<i64>,
    pub(super) end_line: Option<i64>,
}

impl Located {
    pub(super) fn of(place: &Place) -> Self {
        Self {
            path: place.path.clone(),
            line: place.line,
            column: place.column,
            end_line: place.end_line,
        }
    }
}

#[derive(Serialize, ::schemars::JsonSchema)]
pub(super) struct Finding {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) metric: Option<archkeel_contract::Metric>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) unit: Option<archkeel_contract::Unit>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) value: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) max: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) limit_scope: Option<String>,
    pub(super) id: Option<String>,
    pub(super) rule: String,
    pub(super) status: Conformity,
    pub(super) source_component: Option<String>,
    pub(super) target_component: Option<String>,
    pub(super) source: String,
    pub(super) target: Option<String>,
    pub(super) observed_binding: Option<String>,
    pub(super) contract_declaration: Option<String>,
    pub(super) cause: String,
    /// The typed cause of a `REQUIRES` finding; `cause` holds its text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) requires_cause: Option<archkeel_eval::RequiresCause>,
    pub(super) evidence: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) fact_ids: Option<Vec<String>>,
    pub(super) locations: Vec<Located>,
    pub(super) origin: Value,
    pub(super) guidance: Option<String>,
    pub(super) rationale: Option<String>,
    pub(super) from_declared_reach: bool,
    pub(super) declared_by: Vec<String>,
    pub(super) members: Option<Vec<String>>,
    pub(super) path: Vec<Step>,
}

/// One step of the closed path of a cycle or of a chain, with the evidence of its first import.
#[derive(Serialize, ::schemars::JsonSchema)]
pub(super) struct Step {
    pub(super) from: String,
    pub(super) to: String,
    pub(super) imports: usize,
    pub(super) evidence: Vec<String>,
    pub(super) locations: Vec<Located>,
    pub(super) possible: bool,
    pub(super) declared: Vec<DeclaredEdge>,
}

#[derive(Serialize, ::schemars::JsonSchema)]
pub(super) struct Gap {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) affected_rules: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) evidence: Vec<String>,
    pub(super) id: String,
    pub(super) source: &'static str,
    pub(super) kind: String,
    pub(super) rule: Option<String>,
    pub(super) reason: String,
    pub(super) action: Option<String>,
    pub(super) detail: Option<String>,
    pub(super) locations: Vec<Located>,
}

#[derive(Serialize, ::schemars::JsonSchema)]
pub(super) struct Unknown {
    pub(super) rule: String,
    pub(super) why: Option<Value>,
    pub(super) missing: Option<String>,
    pub(super) holds: Vec<Value>,
    pub(super) guidance: Option<String>,
    pub(super) rationale: Option<String>,
}

#[derive(Serialize, ::schemars::JsonSchema)]
pub(super) struct PremiseRow {
    pub(super) rule: String,
    pub(super) kind: String,
    pub(super) subject: String,
    pub(super) premise_id: Option<String>,
    pub(super) decided_by: Option<Value>,
    pub(super) authored_by: Option<Value>,
    pub(super) approved_by: Option<String>,
}

/// Whether a verification rule row came from the contract or from a built-in core check.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ::schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(super) enum RuleOrigin {
    Declared,
    BuiltIn,
}

#[derive(Serialize, ::schemars::JsonSchema)]
pub(super) struct GapBreakdown {
    pub(super) collection: usize,
    pub(super) contract: usize,
}

#[derive(Serialize, ::schemars::JsonSchema)]
pub(super) struct AccessConformance {
    pub(super) items: Vec<crate::rule_publication::AccessConformanceRow>,
}

#[derive(Serialize, ::schemars::JsonSchema)]
pub(super) struct RuleRow {
    pub(super) id: String,
    pub(super) kind: String,
    pub(super) origin: RuleOrigin,
    pub(super) status: Conformity,
    pub(super) rationale: Option<String>,
}
