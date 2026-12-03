// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Source and entity evidence without a language module or package.

use serde::{Deserialize, Serialize};

use super::{Coverage, Evidence, Input, Source};
use crate::ids::{EvidenceId, FactId};
use crate::request::SourceKind;

/// A non-language reply with source evidence and measured coverage.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceFacts {
    /// The snapshot and source digest.
    pub source: Source,
    /// The digested inputs.
    pub inputs: Vec<Input>,
    /// Selected file and gap coverage.
    pub coverage: Coverage,
    /// Locations that the source and entity facts cite.
    pub evidence: Vec<Evidence>,
    /// Files without module or package identities.
    pub sources: Vec<SourceFileFact>,
    /// Entities tied to source and evidence identities.
    pub entities: Vec<EntityFact>,
}

/// A selected source file with no module identity.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceFileFact {
    /// The source identity.
    pub id: FactId,
    /// The bounded source syntax, independent of a language profile.
    pub kind: SourceKind,
    /// Its path within the snapshot.
    pub rel_path: String,
    /// The observation of the file.
    pub evidence_id: EvidenceId,
}

/// An observed entity without a language symbol or module identity.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EntityFact {
    /// The entity identity.
    pub id: FactId,
    /// Its observed shape, not a language symbol.
    pub kind: EntityKind,
    /// The file that owns the entity.
    pub source_id: FactId,
    /// Its observed location.
    pub evidence_id: EvidenceId,
}

/// The type observed in a non-language source.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntityKind {
    /// A deployment declared by a manifest, without runtime proof.
    Deployment,
}
