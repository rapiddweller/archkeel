// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The repository access that directory contract assembly needs.

/// Why a repository path could not be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadFailure {
    /// The reader cannot read the file or directory.
    Unreadable,
    /// The path escapes the repository or uses a symbolic link.
    Escape,
    /// The reader or the assembly reaches its limit.
    TooMany,
}

impl std::fmt::Display for ReadFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Unreadable => "cannot be read",
            Self::Escape => "leaves the repository or is a symbolic link",
            Self::TooMany => "is over the byte or entry limit of the reader",
        })
    }
}

/// Read files and list directories inside one repository without following symbolic links.
pub trait TreeReader {
    /// Read a repository-relative file. Return `None` only when the file is absent.
    fn read(&self, path: &str) -> Result<Option<Vec<u8>>, ReadFailure>;

    /// List the immediate child directories as repository-relative paths. `""` names the root.
    fn child_dirs(&self, dir: &str) -> Result<Vec<String>, ReadFailure>;
}
