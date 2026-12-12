// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The caller-supplied scan identity for one repository run (AD-406).

/// What the caller gives: the scan identity, never facts.
pub struct Identity<'a> {
    /// The canonical absolute repository root.
    pub root: &'a str,
    /// The repository-relative path of the configuration file.
    pub config: &'a str,
    /// Discover the work tree from `root` only when the caller supplied no explicit root.
    pub discover_root: bool,
    /// An optional claim about `HEAD`; the core reads it and refuses a difference.
    pub git_head: Option<&'a str>,
    /// An optional claim about the work tree; the core reads it and refuses a difference.
    pub dirty: Option<bool>,
}
