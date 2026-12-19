// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Container DTO holding all Base-layer table row vectors for `write_base_store`.

use crate::base_graph_types::{
    ElementRow, LocationRow, RelationEvidenceRow, RelationRow, SourceFileRow, SystemMapEdgeRow,
    TopologyTargetHoldRow,
};
use crate::base_verdict_types::{
    AccessConformanceRow, CollectionGapRow, ContractRevisionRow, CoveragePartRow,
    DeclaredDocumentRow, DeclaredLayersRow, EngineeringObservationRow, GapLocationRow, GapRow,
    LimitationRow,
    RationaleRow, RuleHoldRow, RulePremiseRow, RuleVerdictRow, RuleWindowRow, RustIndirectCallRow,
    SourceRow, VerificationSummaryRow, VerificationWindowRow, ViolationRow, WindowInventoryRow,
    WindowPatternRow,
};

/// Single-line sequence/JSON payload row used by `declared_uml` and `declared_hold`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct IndexedJsonRow {
    /// Zero-based sequence index.
    pub seq: i64,
    /// Optional JSON payload string.
    pub body_json: String,
}

/// Typed rows for all Base-layer tables excluding `snapshot_meta`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct BaseTables {
    /// Optional singleton `verification_summary` row.
    pub verification_summary: Option<VerificationSummaryRow>,
    /// Rows for `rationale`.
    pub rationale: Vec<RationaleRow>,
    /// Rows for `rule_verdict`.
    pub rule_verdict: Vec<RuleVerdictRow>,
    /// Rows for `rule_hold`.
    pub rule_hold: Vec<RuleHoldRow>,
    /// Rows for `violation`.
    pub violation: Vec<ViolationRow>,
    /// Rows for `gap`.
    pub gap: Vec<GapRow>,
    /// Rows for `gap_location`.
    pub gap_location: Vec<GapLocationRow>,
    /// Rows for `limitation`.
    pub limitation: Vec<LimitationRow>,
    /// Rows for `access_conformance`.
    pub access_conformance: Vec<AccessConformanceRow>,
    /// Rows for `verification_window`.
    pub verification_window: Vec<VerificationWindowRow>,
    /// Rows for `rule_window`.
    pub rule_window: Vec<RuleWindowRow>,
    /// Rows for `window_pattern`.
    pub window_pattern: Vec<WindowPatternRow>,
    /// Rows for `window_inventory`.
    pub window_inventory: Vec<WindowInventoryRow>,
    /// Rows for `rule_premise`.
    pub rule_premise: Vec<RulePremiseRow>,
    /// Rows for `engineering_observation`.
    pub engineering_observation: Vec<EngineeringObservationRow>,
    /// Rows for `rust_indirect_call`.
    pub rust_indirect_call: Vec<RustIndirectCallRow>,
    /// Rows for `collection_gap`.
    pub collection_gap: Vec<CollectionGapRow>,
    /// Rows for `coverage_part`.
    pub coverage_part: Vec<CoveragePartRow>,
    /// Rows for `source`.
    pub source: Vec<SourceRow>,
    /// Repository-relative excluded source paths for `excluded`.
    pub excluded: Vec<String>,
    /// Rows for `topology_target_hold`.
    pub topology_target_hold: Vec<TopologyTargetHoldRow>,
    /// Rows for `system_map_edge`.
    pub system_map_edge: Vec<SystemMapEdgeRow>,
    /// Optional row for `contract_revision` (non-empty only in `Target` mode).
    pub contract_revision: Option<ContractRevisionRow>,
    /// Rows for `declared_layers`.
    pub declared_layers: Vec<DeclaredLayersRow>,
    /// Rows for `declared_uml`.
    pub declared_uml: Vec<IndexedJsonRow>,
    /// Rows for `declared_document`.
    pub declared_document: Vec<DeclaredDocumentRow>,
    /// Rows for `declared_hold`.
    pub declared_hold: Vec<IndexedJsonRow>,
    /// Rows for `source_file`.
    pub source_file: Vec<SourceFileRow>,
    /// Rows for `location`.
    pub location: Vec<LocationRow>,
    /// Rows for `element`.
    pub element: Vec<ElementRow>,
    /// Rows for `relation`.
    pub relation: Vec<RelationRow>,
    /// Rows for `relation_evidence`.
    pub relation_evidence: Vec<RelationEvidenceRow>,
}
