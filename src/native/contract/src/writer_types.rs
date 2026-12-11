// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The store boundary, errors, receipt and constants of the Contract Writer (AD-3405).

use crate::policy::TreeReader;

/// The layout file beside the root node: positions only, outside the authorization identity.
pub(crate) const LAYOUT_FILE: &str = ".archkeel.layout.json";

/// Why a file could not be written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteFailure {
    /// The path escapes the repository or uses a symbolic link.
    Escape,
    /// The store cannot write the file.
    Unwritable,
    /// The target or a parent directory changed between the check and the rename.
    Changed,
    /// The write failed and the temporary file of the writer could not be removed.
    Residue,
    /// The rename succeeded, but the file is not at its path from the root.
    Misplaced,
    /// The write is done; earlier temporary files of this file could not be removed.
    Leftover,
}

/// A repository that the writer can read and change. The store owns the safety of its paths.
pub trait ContractStore: TreeReader {
    /// Replace or create one repository-relative file with these bytes. Parent directories are created.
    fn write(&self, path: &str, bytes: &[u8]) -> Result<(), WriteFailure>;

    /// Run `work` while this process holds the one exclusive lock of the contract. The writer reads, checks and
    /// writes inside it.
    fn exclusive<T>(&self, work: impl FnOnce() -> T) -> Result<T, WriteFailure>;
}

/// Why an edit changed nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WriteError {
    /// The document changed after the caller read it. Nothing was written.
    Stale {
        /// The revision the caller holds.
        expected: String,
        /// The revision on disk, when it could be read.
        current: Option<String>,
    },
    /// The edit or the resulting tree is not valid: the reason, as the reader words it.
    Invalid(String),
    /// A path of the edit is not safe, or the store refused it. Nothing was written.
    Unsafe(String),
    /// A Contract exists already: `init_contract` never overwrites one. Nothing was written.
    Exists(String),
    /// The rename happened, and the file is not at its path from the root. The write DID happen.
    UnsafeAfterWrite {
        /// The repository-relative file that the writer replaced.
        file: String,
        /// What is known.
        message: String,
    },
    /// The store failed before the write. Nothing was written.
    Store(String),
    /// The store failed at or after the write: the write may or did happen (a temporary file may remain, or
    /// the new revision could not be read).
    StoreAfterWrite {
        /// The repository-relative file that the writer was writing.
        file: String,
        /// What is known.
        message: String,
    },
}

/// The result of an applied edit: the new revision and the files that changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Receipt {
    /// The revision of the document after the edit.
    pub revision: String,
    /// The repository-relative files that the edit wrote.
    pub files: Vec<String>,
}

/// The revision of a repository that holds no Contract: what `init_contract` expects.
pub(crate) const NO_CONTRACT_REVISION: &str = "none";
