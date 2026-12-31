// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! What a path of the module resolver names: a module edge, a crate, or nothing the scan can say.

use crate::resolve::Named;

/// A module that a path names: the file that holds it and the first segment after it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Edge {
    /// The module id of the file that holds the target.
    pub module: String,
    /// The module of the target itself: an inline `mod` has its own, below its file.
    pub lexical: String,
    /// The segment after the deepest module, or `None` when the path ends at a module.
    pub symbol: Option<String>,
    /// True when more path segments follow `symbol`.
    pub has_tail: bool,
    /// 0 for `crate::`, 1 for `self::` and a child name, `n + 1` for `super::` n times.
    pub level: i64,
}

/// How far the resolver follows the imports of the modules that a path names.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Reach {
    /// It stops at the last module that the path itself writes.
    Written,
    /// It goes on through a re-exported module (AD-772).
    Module,
    /// It also takes the import of an item from this crate into another crate.
    Import(usize),
}

impl Reach {
    pub(super) fn origin_crate(self) -> Option<usize> {
        match self {
            Self::Import(origin) => Some(origin),
            Self::Written | Self::Module => None,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// The path names no module of this crate (a type, a function, or a direct crate root).
    None,
    Edge(Edge),
    /// A `use` or `extern crate` binding in a module of this crate resolves the path to a
    /// sysroot or external crate.
    Crate(Named),
    /// The scan cannot say which module the path names, and says why.
    Unknown(String),
}
