// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Typed DTOs for probing, building, and publishing persistent SQLite stores.

use std::path::PathBuf;

use crate::base_types::BaseTables;
use crate::code_types::CodeTables;
use crate::schema::{ArtifactKind, LayerKind};

/// Target location and size bounds for one persistent SQLite store write or probe.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StorePlan {
    /// Root cache directory shared across repositories.
    pub cache_root: PathBuf,
    /// SHA-256 hex digest of the canonical repository root.
    pub repo_hash: String,
    /// Final immutable store file path.
    pub final_path: PathBuf,
    /// Maximum total cache size in bytes.
    pub max_cache_bytes: u64,
    /// Maximum single store file size in bytes.
    pub max_generation_bytes: u64,
}

/// Expected store identity checked by [`crate::probe_store`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StoreIdentityCheck<'a> {
    /// Canonical repository root path recorded in `snapshot_meta.root`.
    pub canonical_root: &'a str,
    /// Store layer (`base` or `code`).
    pub layer: LayerKind,
    /// Content-addressed collector evidence key.
    pub evidence_key: &'a str,
    /// Secondary key (`decision_key` for Base, `code_key` for Code).
    pub secondary_key: &'a str,
    /// Optional build digest of the evaluator/report crates (Base only).
    pub eval_build: Option<&'a str>,
}

/// Result of probing an existing store file on disk.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProbeOutcome {
    /// Store exists, matches `CURRENT_STORE_FORMAT`, is complete, and matches expected keys.
    Hit {
        /// SQLite `PRAGMA user_version` observed on the file.
        user_version: u32,
        /// Build-time Git HEAD stored in `snapshot_meta.built_at_head`.
        built_at_head: Option<String>,
        /// Build-time dirty flag stored in `snapshot_meta.built_dirty`.
        built_dirty: Option<bool>,
        /// Stored verdict exit code (`None` for Target, Discovery, or Code layers).
        exit_code: Option<i64>,
    },
    /// Store file does not exist at `final_path`.
    Missing,
    /// Store file exists but is incomplete, corrupt, wrong version, or key-mismatched.
    Incompatible {
        /// Human-readable reason explaining why the file could not be reused.
        reason: String,
    },
}

/// Changes to the repository input inventory since the Base snapshot was published.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ChangedInputs {
    /// Lexicographically first changed repository-relative path.
    pub first_path: String,
    /// Number of unique changed paths, including additions and deletions.
    pub count: usize,
}

/// Receipt returned after an atomic store publication succeeds.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StoreReceipt {
    /// Final published store path.
    pub path: PathBuf,
    /// Final published file size in bytes.
    pub bytes: u64,
    /// Bytes reclaimed by cache eviction during publication.
    pub reclaimed_bytes: u64,
    /// SQLite `PRAGMA user_version` committed on the store.
    pub user_version: u32,
}

/// Metadata row written last into `snapshot_meta` with `complete = 1`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SnapshotMeta<'a> {
    /// Artifact kind (`verification`, `discovery`, or `target`).
    pub artifact_kind: ArtifactKind,
    /// Content-addressed collector evidence key.
    pub evidence_key: &'a str,
    /// Contract + evidence decision key (Base layer).
    pub decision_key: Option<&'a str>,
    /// Code collector key (Code layer).
    pub code_key: Option<&'a str>,
    /// Compiler evidence key (explicit on Base `snapshot_meta`).
    pub compiler_evidence_key: Option<&'a str>,
    /// Build digest of eval/report/core/store crates.
    pub eval_build: Option<&'a str>,
    /// Canonical repository root path.
    pub root: &'a str,
    /// Evaluated contract tree revision digest.
    pub contract_revision: Option<&'a str>,
    /// Contract digest published in verification.
    pub contract_digest: Option<&'a str>,
    /// Build-time Git HEAD commit (never current head).
    pub built_at_head: Option<&'a str>,
    /// Build-time working-tree dirty state.
    pub built_dirty: Option<bool>,
    /// Root component ID from the contract tree.
    pub system_id: Option<&'a str>,
    /// Root component name from the contract tree.
    pub system_name: Option<&'a str>,
    /// Whether all producers recorded limitations (`AD-4421`).
    pub limitations_recorded: bool,
    /// Relative config file path requested for this snapshot (`#2913`).
    pub config_path: &'a str,
    /// Whether system-wide scanning mode was requested for this snapshot (`#2913`).
    pub system_mode: bool,
}

/// Typed input payload for [`crate::write_base_store`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BaseStoreInput<'a> {
    /// Store metadata written into `snapshot_meta`.
    pub meta: SnapshotMeta<'a>,
    /// Typed Base-layer table rows written before `snapshot_meta`.
    pub tables: &'a BaseTables,
}

/// Typed input payload for [`crate::write_code_store`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CodeStoreInput<'a> {
    /// Store metadata written into `snapshot_meta`.
    pub meta: SnapshotMeta<'a>,
    /// Typed Code-layer delta and index table rows written before `snapshot_meta`.
    pub tables: &'a CodeTables,
}
