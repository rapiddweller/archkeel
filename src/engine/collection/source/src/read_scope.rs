// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Which paths of the source tree a collector may read (#3013).
//!
//! A stored verdict stays valid only while its inputs stay the same. The evidence key binds the
//! Git inventory and the declared extra inputs, so a collector reads only those paths. A path
//! outside the set is never probed on disk: a new ignored file then cannot change a result.

use std::collections::{BTreeSet, VecDeque};
use std::fs;
use std::path::Path;
use std::sync::Arc;

use crate::paths::{dirname, join, normpath};

/// The most links that one path may pass through under the Git inventory; more is a refusal.
const MAX_LINKS: usize = 40;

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

/// Where a path leads under the Git inventory, decided from the listing and the text of each
/// listed link only: a path outside the inventory is never probed on disk (#3013, D1, D2).
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Listed {
    /// A listed file or a directory that holds listed paths (case A).
    Path(String),
    /// The path is not listed, and no link text leads to it.
    Absent,
    /// A link leads to a path inside the repository that the inventory does not list: missing,
    /// or ignored by Git (case B).
    Unlisted,
    /// A link leads out of the repository, or the links form a cycle or a long chain (case C).
    Escapes,
}

impl ReadScope {
    /// Resolve the written path `rel` below `root` through the listing. Each listed link is
    /// followed by its text, read from the link itself. Only listed paths are looked up on disk.
    /// `Whole` lists everything, so call this only for `Inventory`.
    pub(crate) fn resolve(&self, root: &Path, rel: &str) -> Listed {
        // Each part carries whether it comes from the text of a link.
        let mut pending: VecDeque<(String, bool)> = normpath(rel)
            .split('/')
            .map(|part| (part.to_owned(), false))
            .collect();
        let mut current = String::new();
        let mut links = 0;
        while let Some((part, from_link)) = pending.pop_front() {
            // A part of a link text that leaves the root or names nothing is case C or B.
            let (above, missing) = if from_link {
                (Listed::Escapes, Listed::Unlisted)
            } else {
                (Listed::Absent, Listed::Absent)
            };
            if part.is_empty() || part == "." {
                continue;
            }
            if part == ".." && current.is_empty() {
                return above;
            }
            if part == ".." {
                current = dirname(&current).to_owned();
                continue;
            }
            let candidate = join(&current, &part);
            let file = self.file(&candidate);
            if !file && !self.directory(&candidate) {
                return missing;
            }
            if !file {
                current = candidate;
                continue;
            }
            let Ok(target) = fs::read_link(root.join(&candidate)) else {
                current = candidate;
                continue;
            };
            links += 1;
            let text = target.to_str().filter(|_| !target.is_absolute());
            let Some(text) = text.filter(|_| links <= MAX_LINKS) else {
                return Listed::Escapes;
            };
            prepend(&mut pending, text);
        }
        Listed::Path(if current.is_empty() {
            ".".to_owned()
        } else {
            current
        })
    }
}

/// Put the parts of a link text before the parts that remain to resolve.
fn prepend(pending: &mut VecDeque<(String, bool)>, text: &str) {
    for piece in text.rsplit('/') {
        pending.push_front((piece.to_owned(), true));
    }
}

/// Whether a directory with sources can be behind the link `rel` whose target the inventory does not
/// list. Only the name of the link decides, so a missing and an ignored target give one result. A
/// collector selects a link with the extension of its language as a source file.
pub(crate) fn can_be_directory(rel: &str) -> bool {
    Path::new(rel).extension().is_none()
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
