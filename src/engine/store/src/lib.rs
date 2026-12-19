// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Persistent SQLite store DDL, locking, eviction, and atomic publication.

#![deny(unreachable_pub)]

mod base_graph_types;
mod base_graph_write;
mod base_types;
mod base_verdict_types;
mod base_write;
mod code_types;
mod code_write;
mod error;
mod locks;
mod schema;
mod store_io;
mod types;

pub use base_graph_types::{
    ElementRow, LocationRow, RelationEvidenceRow, RelationKind, RelationResolution, RelationRow,
    SourceFileRow, SystemMapEdgeRow, TopologyTargetHoldRow,
};
pub use base_types::{BaseTables, IndexedJsonRow};
pub use base_verdict_types::{
    AccessConformanceRow, CollectionGapRow, ContractRevisionRow, CoveragePartRow,
    DeclaredDocumentRow, DeclaredLayersRow, EngineeringObservationRow, GapLocationRow, GapRow,
    LimitationRow, RationaleRow, RuleHoldRow, RulePremiseRow, RuleVerdictRow, RuleWindowRow,
    RustIndirectCallRow, SourceRow, VerificationSummaryRow, VerificationWindowRow, ViolationRow,
    WindowInventoryRow, WindowPatternRow,
};
pub use code_types::{
    BaseIndex, CodeBodyRow, CodeCoverageRow, CodeFileGapRow, CodeFileRow, CodeNavigationRow,
    CodeTables,
};
pub use error::StoreError;
pub use locks::lease_path;
pub use schema::{
    schema_python_module, ArtifactKind, LayerKind, BUILDER_LOCK, BUILDING_PREFIX,
    CURRENT_STORE_FORMAT, LEASE_LOCK_PREFIX, LEASE_SLOTS, PUBLISHER_LOCK, STORE_PAGE_SIZE,
    STRIPPED_BODY_FIELDS,
};
pub use store_io::{
    changed_inputs, probe_store, read_base_index, write_base_store, write_code_store,
};
pub use types::{
    BaseStoreInput, ChangedInputs, CodeStoreInput, ProbeOutcome, SnapshotMeta, StoreIdentityCheck,
    StorePlan, StoreReceipt,
};
