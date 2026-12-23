// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Which paths of the source tree a collector may read (#3013).
//!
//! A stored verdict stays valid only while its inputs stay the same. The evidence key binds the
//! Git inventory and the declared extra inputs, so a collector reads only those paths. A path
//! outside the set is never probed on disk: a new ignored file then cannot change a result.

use std::collections::BTreeSet;
use std::sync::Arc;

use crate::paths::normpath;

/// The paths that a collector may read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReadScope {
    /// Only these repository-relative paths: the inputs of the evidence key.
    Inventory(Arc<BTreeSet<String>>),
    /// Every file below the root, for a tree that no evidence key covers.
    Whole,
}

impl ReadScope {
    /// Whether the written path `rel` is in the scope: it is listed, it is a directory that holds
    /// a listed path, or a listed entry above it is a link to a directory.
    pub(crate) fn names(&self, rel: &str) -> bool {
        let Self::Inventory(paths) = self else {
            return true;
        };
        let rel = normpath(rel);
        rel == "."
            || paths.contains(&rel)
            || holds(paths, &rel)
            || ancestors(&rel).any(|above| paths.contains(above))
    }

    /// Whether the real path `real` of a file is listed.
    pub(crate) fn file(&self, real: &str) -> bool {
        match self {
            Self::Inventory(paths) => paths.contains(real),
            Self::Whole => true,
        }
    }

    /// Whether the real path `real` of a directory holds a listed path.
    pub(crate) fn directory(&self, real: &str) -> bool {
        match self {
            Self::Inventory(paths) => real == "." || holds(paths, real),
            Self::Whole => true,
        }
    }
}

fn holds(paths: &BTreeSet<String>, dir: &str) -> bool {
    let prefix = format!("{dir}/");
    paths
        .range(prefix.clone()..)
        .next()
        .is_some_and(|path| path.starts_with(&prefix))
}

fn ancestors(rel: &str) -> impl Iterator<Item = &str> {
    rel.match_indices('/').map(|(at, _)| &rel[..at])
}
