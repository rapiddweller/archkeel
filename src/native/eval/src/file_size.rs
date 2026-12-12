// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The path and count that a file size violation cites (AD-1870).

/// A file whose physical line count exceeds the rule limit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OversizedFile {
    /// The stable id of this violation.
    pub id: String,
    /// The rule that the file breaks.
    pub rule: String,
    /// The repository-relative path.
    pub path: String,
    /// The observed count.
    pub lines: u64,
}
