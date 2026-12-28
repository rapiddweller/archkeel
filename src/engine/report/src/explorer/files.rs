// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! File observations and their references in the same part.

use std::collections::HashMap;

use archkeel_facts::envelope::FileFact;
use archkeel_facts::ids::{EvidenceId, FactId};
use schemars::JsonSchema;
use serde::Serialize;

/// A file observation with the original fact and evidence IDs.
#[derive(Clone, Serialize, JsonSchema)]
#[schemars(description = "")]
pub struct ObservedFile {
    id: FactId,
    module: String,
    pub(crate) path: String,
    evidence_id: EvidenceId,
    #[serde(skip_serializing_if = "Option::is_none")]
    is_test: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    physical_lines: Option<u64>,
}

impl From<&FileFact> for ObservedFile {
    fn from(file: &FileFact) -> Self {
        Self {
            id: file.id.clone(),
            path: file.rel_path.clone(),
            module: file.module.as_str().to_owned(),
            evidence_id: file.evidence_id.clone(),
            is_test: file.is_test,
            physical_lines: file.physical_lines,
        }
    }
}

#[derive(Serialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum FileReference {
    Observed { id: FactId },
    NotObserved,
    Ambiguous,
}

pub(super) type Files<'a> = HashMap<&'a str, Vec<&'a FileFact>>;

pub(super) fn file_reference(files: &Files<'_>, module: &str, path: Option<&str>) -> FileReference {
    let mut matching = files
        .get(module)
        .into_iter()
        .flatten()
        .filter(|file| path.is_none_or(|path| file.rel_path == path));
    match (matching.next(), matching.next()) {
        (Some(file), None) => FileReference::Observed {
            id: file.id.clone(),
        },
        (Some(_), Some(_)) => FileReference::Ambiguous,
        (None, _) => FileReference::NotObserved,
    }
}
