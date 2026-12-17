// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Source and entity evidence without a language module or package.

use serde::{Deserialize, Serialize};

use super::limits::ScopeStates;
use crate::envelope_vocab::Role;
use crate::ids::{EvidenceId, FactId};
use crate::measures::FileMeasures;
use crate::record::Record;
use crate::sections::GapFact;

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

/// A bounded source kind that does not imply a language module.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ::schemars::JsonSchema)]
#[serde(tag = "source", rename_all = "snake_case", deny_unknown_fields)]
pub enum SourceKind {
    /// A manifest with named entities.
    Manifest,
}

/// `dirty` is a Boolean, or the text `unknown` when the host could not read the work tree.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ::schemars::JsonSchema)]
#[serde(untagged)]
pub enum Dirty {
    /// Whether the tree has uncommitted changes.
    Known(bool),
    /// The tool could not tell.
    Unknown(UnknownDirty),
}

closed! {
    /// The value of `dirty` when the tool cannot tell.
    pub enum UnknownDirty {
        /// The tool could not tell whether the tree is dirty.
        Unknown = "unknown",
    }
}

/// The source that the reply covers: commit, dirty state, scope and digest.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ::schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Source {
    /// Whether the tree has uncommitted changes.
    pub dirty: Dirty,
    /// The commit that the tree is at.
    pub git_head: String,
    /// The scan roots that the reply covers.
    pub scope: Vec<String>,
    /// The digest of the inputs of the reply.
    pub source_digest: String,
}

/// One input that the scan digests.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ::schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Input {
    /// The digest of the content.
    pub digest: String,
    /// The path of the input.
    pub path: String,
    /// The role of the input.
    pub role: Role,
}

/// How much of the scope the collection read, and its gaps.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ::schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Coverage {
    /// Measured states of the collected streams. An older archive does not state these.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope_states: Option<ScopeStates>,
    /// How many files the collector parsed.
    pub files_parsed: u64,
    /// How many files the collector read.
    pub files_read: u64,
    /// True when the collection covers the whole scope.
    pub full_scope: bool,
    /// The gaps that keep the scope from being complete.
    pub gaps: Vec<Record<GapFact>>,
    /// The per-file counts, when the request asks for them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measures: Option<Vec<FileMeasures>>,
    /// The paths of the files that the scan selected.
    pub selected_files: Vec<String>,
    /// Why the optional source call navigation is partial (AD-4412). No verdict reads it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub source_call_limitations: Vec<String>,
}

/// One place in a source file that a fact cites.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ::schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    /// The id of the evidence record.
    pub id: EvidenceId,
    /// The path of the file, relative to the root.
    pub file: String,
    /// The line of the place, counted from 1.
    pub line: i64,
    /// The last line of the place.
    pub end_line: i64,
    /// The column of the place.
    pub column: i64,
    /// The text at the place.
    pub excerpt: String,
}
