// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Edit the marker-6 contract through the one Contract Writer (AD-3405, slice S4).
//!
//! `contract_edit` writes DRAFT INTENT into the working tree. It authorizes nothing: authorization is the
//! protected Git review of the revision (O1, O2), a separate decision. A caller that sends an edit, an agent
//! included, authorizes nothing. Studio, the command
//! line and MCP send the same request; the writer in `archkeel-contract` decides, the repository boundary of
//! `archkeel-runner` writes.

use archkeel_contract::{edit_contract, ContractStore, WriteError, WriteFailure};
use archkeel_runner::{ContractFiles, Identity};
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

fn failure(error: archkeel_runner::DirectoryReadError) -> WriteFailure {
    match error {
        archkeel_runner::DirectoryReadError::Escape => WriteFailure::Escape,
        archkeel_runner::DirectoryReadError::Changed => WriteFailure::Changed,
        archkeel_runner::DirectoryReadError::Residue => WriteFailure::Residue,
        archkeel_runner::DirectoryReadError::Misplaced => WriteFailure::Misplaced,
        archkeel_runner::DirectoryReadError::Leftover => WriteFailure::Leftover,
        _ => WriteFailure::Unwritable,
    }
}

/// What an edit came to. The one definition: the command line, MCP and Studio only show it.
///
/// * `applied`: the edit succeeded; one file was replaced.
/// * `refused`: no Contract content changed. The `cause` says why.
/// * `could_not_run`: the request was not executed.
/// * `failed_after_write`: a write may or did happen. Read the current revision before retrying.
/// * `unknown_outcome`: the answer was lost or cannot be trusted. Only a caller that lost the answer can
///   report it; the Core never sends it. Read the current revision before retrying.
///
/// The exit class, the caller-side outcomes and the retry rule are methods of this enum; the shell reads them
/// from the generated `schema/archkeel-edit-outcomes-1.json`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Outcome {
    Applied,
    Refused,
    CouldNotRun,
    FailedAfterWrite,
    /// Stated by the caller only; kept here so that the one definition holds all five.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "the Core never sends it; the caller states it")
    )]
    #[serde(rename = "unknown_outcome")]
    Unknown,
}

impl Outcome {
    #[cfg(test)]
    pub(crate) const ALL: [Outcome; 5] = [
        Outcome::Applied,
        Outcome::Refused,
        Outcome::CouldNotRun,
        Outcome::FailedAfterWrite,
        Outcome::Unknown,
    ];

    /// The exit class of the command line. The one table; the shell reads it from the generated file.
    pub(crate) const fn exit_code(self) -> u8 {
        match self {
            Outcome::Applied => 0,
            Outcome::Refused => 1,
            Outcome::CouldNotRun => 2,
            Outcome::FailedAfterWrite | Outcome::Unknown => 3,
        }
    }

    /// The caller states these two itself: a request it did not send, an answer it lost. The Core also
    /// sends `could_not_run` for a request that is not an edit; it never sends `unknown_outcome`.
    #[cfg(test)]
    pub(crate) const fn caller_side(self) -> bool {
        matches!(self, Outcome::CouldNotRun | Outcome::Unknown)
    }

    #[cfg(test)]
    pub(crate) const fn core_sends(self) -> bool {
        !matches!(self, Outcome::Unknown)
    }

    /// A write may have happened: the caller must read the current revision before it retries.
    #[cfg(test)]
    pub(crate) const fn read_revision_before_retry(self) -> bool {
        matches!(self, Outcome::FailedAfterWrite | Outcome::Unknown)
    }
}

/// The text of `schema/archkeel-edit-outcomes-1.json`, generated from `Outcome`.
#[cfg(test)]
pub(crate) fn outcomes_text() -> String {
    let rows: Vec<_> = Outcome::ALL
        .iter()
        .map(|outcome| {
            serde_json::json!({
                "name": serde_json::to_value(outcome).unwrap(),
                "exit_code": outcome.exit_code(),
                "caller_side": outcome.caller_side(),
                "core_sends": outcome.core_sends(),
                "read_revision_before_retry": outcome.read_revision_before_retry(),
            })
        })
        .collect();
    let document =
        serde_json::json!({"schema_version": "archkeel-edit-outcomes-1", "outcomes": rows});
    serde_json::to_string_pretty(&document).unwrap() + "\n"
}

/// Why an edit did not apply. A cause is separate from the outcome: the outcome says what happened to the
/// Contract; the cause says what went wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Cause {
    /// The document changed after the caller read it.
    Stale,
    /// The edit or the resulting tree is not valid.
    Invalid,
    /// A path or the store refused the write as unsafe.
    Unsafe,
    /// The store failed.
    Store,
    /// A Contract exists already; `init_contract` never overwrites one.
    Exists,
}

/// The answer to an edit request.
#[derive(Serialize)]
pub(crate) struct EditResult {
    schema_version: &'static str,
    outcome: Outcome,
    exit_code: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    cause: Option<Cause>,
    #[serde(skip_serializing_if = "Option::is_none")]
    revision: Option<String>,
    files: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<String>,
}

fn answer(
    outcome: Outcome,
    cause: Option<Cause>,
    files: Vec<String>,
    message: Option<String>,
) -> EditResult {
    EditResult {
        schema_version: "archkeel-core-edit-2",
        outcome,
        exit_code: outcome.exit_code(),
        cause,
        revision: None,
        files,
        message,
    }
}

fn refused(cause: Cause, message: String, revision: Option<String>) -> EditResult {
    EditResult {
        revision,
        ..answer(Outcome::Refused, Some(cause), Vec::new(), Some(message))
    }
}

/// The request cannot be executed: it is not an edit request.
pub(crate) fn could_not_run(message: &str) -> EditResult {
    answer(
        Outcome::CouldNotRun,
        Some(Cause::Invalid),
        Vec::new(),
        Some(message.to_owned()),
    )
}

/// Apply one typed edit, if the document is still at `expected`.
pub(crate) fn edit(
    identity: &Identity<'_>,
    budget: u64,
    expected: &str,
    request: &serde_json::Value,
) -> EditResult {
    let store = match ContractFiles::directory(identity, budget, None) {
        Ok(directories) => RepositoryReader(directories),
        Err(error) => return refused(Cause::Store, error.to_string(), None),
    };
    result_of(edit_contract(
        &store,
        expected,
        request.to_string().as_bytes(),
    ))
}

/// The answer for the outcome of the writer. `refused` means that no Contract content changed; a write that
/// may or did happen is `failed_after_write` with the files that are known. The class comes from the typed
/// error, never from its message.
pub(crate) fn result_of(outcome: Result<archkeel_contract::Receipt, WriteError>) -> EditResult {
    match outcome {
        Ok(receipt) => EditResult {
            revision: Some(receipt.revision),
            ..answer(Outcome::Applied, None, receipt.files, None)
        },
        Err(WriteError::Stale { expected, current }) => refused(
            Cause::Stale,
            format!("the document changed since the revision {expected}"),
            current,
        ),
        Err(WriteError::Invalid(message)) => refused(Cause::Invalid, message, None),
        Err(WriteError::Unsafe(message)) => refused(Cause::Unsafe, message, None),
        Err(WriteError::Store(message)) => refused(Cause::Store, message, None),
        Err(WriteError::Exists(message)) => refused(Cause::Exists, message, None),
        Err(WriteError::UnsafeAfterWrite { file, message }) => {
            failed_after_write(Cause::Unsafe, file, message)
        }
        Err(WriteError::StoreAfterWrite { file, message }) => {
            failed_after_write(Cause::Store, file, message)
        }
    }
}

fn failed_after_write(cause: Cause, file: String, message: String) -> EditResult {
    let message = format!("{message}; read the current revision before retrying");
    answer(
        Outcome::FailedAfterWrite,
        Some(cause),
        vec![file],
        Some(message),
    )
}

#[cfg(test)]
#[path = "../tests/unit/contract_edit_unit_tests.rs"]
mod tests;
