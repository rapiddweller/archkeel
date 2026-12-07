// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Edit the marker-6 contract through the one Contract Writer (AD-3405, slice S4).
//!
//! `contract_edit` writes DRAFT INTENT into the working tree. It authorizes nothing: authorization is the
//! protected Git review of the revision (O1, O2), a separate decision. A caller that sends an edit, an agent
//! included, authorizes nothing. Studio, the command
//! line and MCP send the same request; the writer in `archkeel-contract` decides, the repository boundary of
//! `archkeel-collect` writes.

use archkeel_collect::{ContractFiles, Identity};
use archkeel_contract::{edit_contract, ContractStore, WriteError, WriteFailure};
use serde::Serialize;

use crate::contract_operation::RepositoryReader;

impl ContractStore for RepositoryReader {
    fn write(&self, path: &str, bytes: &[u8]) -> Result<(), WriteFailure> {
        self.0.write(path, bytes).map_err(failure)
    }

    fn exclusive<T>(&self, work: impl FnOnce() -> T) -> Result<T, WriteFailure> {
        self.0.exclusive(work).map_err(failure)
    }
}

fn failure(error: archkeel_collect::DirectoryReadError) -> WriteFailure {
    match error {
        archkeel_collect::DirectoryReadError::Escape => WriteFailure::Escape,
        archkeel_collect::DirectoryReadError::Changed => WriteFailure::Changed,
        archkeel_collect::DirectoryReadError::Residue => WriteFailure::Residue,
        archkeel_collect::DirectoryReadError::Misplaced => WriteFailure::Misplaced,
        _ => WriteFailure::Unwritable,
    }
}

/// The answer to an edit request: applied with the new revision, or refused with the reason and nothing written.
#[derive(Serialize)]
pub(crate) struct EditResult {
    schema_version: &'static str,
    outcome: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    kind: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    revision: Option<String>,
    files: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<String>,
}

fn refused(kind: &'static str, message: String, revision: Option<String>) -> EditResult {
    EditResult {
        schema_version: "archkeel-core-edit-1",
        outcome: "refused",
        kind: Some(kind),
        revision,
        files: Vec::new(),
        message: Some(message),
    }
}

/// Apply one typed edit, if the document is still at `expected`.
pub(crate) fn edit(
    identity: &Identity<'_>,
    budget: u64,
    expected: &str,
    request: &serde_json::Value,
) -> EditResult {
    let store = match ContractFiles::directory(identity, budget) {
        Ok(directories) => RepositoryReader(directories),
        Err(error) => return refused("store", error.to_string(), None),
    };
    result_of(edit_contract(
        &store,
        expected,
        request.to_string().as_bytes(),
    ))
}

/// The answer for the outcome of the writer. `refused` means strictly that nothing was written; a write that
/// may or did happen is `failed_after_write` with the files that are known. The class comes from the typed
/// error, never from its message.
pub(crate) fn result_of(outcome: Result<archkeel_contract::Receipt, WriteError>) -> EditResult {
    match outcome {
        Ok(receipt) => EditResult {
            schema_version: "archkeel-core-edit-1",
            outcome: "applied",
            kind: None,
            revision: Some(receipt.revision),
            files: receipt.files,
            message: None,
        },
        Err(WriteError::Stale { expected, current }) => refused(
            "stale",
            format!("the document changed since the revision {expected}"),
            current,
        ),
        Err(WriteError::Invalid(message)) => refused("invalid", message, None),
        Err(WriteError::Unsafe(message)) => refused("unsafe", message, None),
        Err(WriteError::Store(message)) => refused("store", message, None),
        Err(WriteError::UnsafeAfterWrite { file, message }) => {
            failed_after_write("unsafe_after_write", file, message)
        }
        Err(WriteError::StoreAfterWrite { file, message }) => {
            failed_after_write("store_after_write", file, message)
        }
    }
}

fn failed_after_write(kind: &'static str, file: String, message: String) -> EditResult {
    EditResult {
        schema_version: "archkeel-core-edit-1",
        outcome: "failed_after_write",
        kind: Some(kind),
        revision: None,
        files: vec![file],
        message: Some(message),
    }
}

#[cfg(test)]
#[path = "contract_edit_unit_tests.rs"]
mod tests;
