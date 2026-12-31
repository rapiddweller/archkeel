// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The revision of a marker-6 document and the tree overlay that predicts it (AD-3405). A child of the writer:
//! the writer owns the errors; this file owns how a revision and its documents come from one tree.

use std::cell::RefCell;
use std::collections::BTreeMap;

use serde_json::Value;

#[cfg(test)]
use super::types::ContractStore;
use super::types::{WriteError, LAYOUT_FILE};
use crate::model::ContractDigest;
use crate::policy::{assemble_directory_tree, ContractTree, ReadFailure, TreeReader};

/// The tree as the caller sees it: the files, with the changed ones replaced.
pub(super) struct Overlay<'a, S> {
    pub(super) base: &'a S,
    pub(super) files: BTreeMap<String, Vec<u8>>,
}

impl<S: TreeReader> TreeReader for Overlay<'_, S> {
    fn read(&self, path: &str) -> Result<Option<Vec<u8>>, ReadFailure> {
        if let Some(bytes) = self.files.get(path) {
            return Ok(Some(bytes.clone()));
        }
        match self.base.read(path) {
            // A directory that only the edit creates does not exist in the repository yet: no file is there.
            Err(ReadFailure::Unreadable) => {
                let parent = path.rsplit_once('/').map_or("", |(parent, _)| parent);
                let below = format!("{parent}/");
                if !parent.is_empty() && self.files.keys().any(|file| file.starts_with(&below)) {
                    Ok(None)
                } else {
                    Err(ReadFailure::Unreadable)
                }
            }
            other => other,
        }
    }

    fn child_dirs(&self, dir: &str) -> Result<Vec<String>, ReadFailure> {
        let created = !dir.is_empty()
            && self
                .files
                .keys()
                .any(|file| file.starts_with(&format!("{dir}/")));
        let held = match self.base.child_dirs(dir) {
            Err(ReadFailure::Unreadable) if created => Vec::new(),
            other => other?,
        };
        let mut dirs: std::collections::BTreeSet<String> = held.into_iter().collect();
        let prefix = if dir.is_empty() {
            String::new()
        } else {
            format!("{dir}/")
        };
        for file in self.files.keys() {
            let Some(rest) = file.strip_prefix(&prefix) else {
                continue;
            };
            if let Some((child, _)) = rest.split_once('/') {
                dirs.insert(format!("{prefix}{child}"));
            }
        }
        Ok(dirs.into_iter().collect())
    }
}

/// One revision snapshot together with the raw bytes read for each node file during assembly.
pub(super) struct RevisionSnapshot {
    pub(super) revision: String,
    pub(super) documents: BTreeMap<String, Value>,
    pub(super) raw: BTreeMap<String, Vec<u8>>,
}

struct RecordingReader<'a, S> {
    inner: &'a S,
    files: RefCell<BTreeMap<String, Vec<u8>>>,
}

impl<S: TreeReader> TreeReader for RecordingReader<'_, S> {
    fn read(&self, path: &str) -> Result<Option<Vec<u8>>, ReadFailure> {
        let result = self.inner.read(path)?;
        if let Some(bytes) = &result {
            self.files
                .borrow_mut()
                .insert(path.to_owned(), bytes.clone());
        }
        Ok(result)
    }

    fn child_dirs(&self, dir: &str) -> Result<Vec<String>, ReadFailure> {
        self.inner.child_dirs(dir)
    }
}

/// The revision of the document: the node files, and the layout file beside them.
pub(super) fn revision(
    reader: &impl TreeReader,
) -> Result<(String, BTreeMap<String, Value>), WriteError> {
    let tree =
        assemble_directory_tree(reader).map_err(|error| WriteError::Invalid(error.to_string()))?;
    revision_of(&tree, reader)
}

/// Read the revision and capture raw bytes of each node file in the same single pass.
pub(super) fn revision_with_raw(reader: &impl TreeReader) -> Result<RevisionSnapshot, WriteError> {
    let recording = RecordingReader {
        inner: reader,
        files: RefCell::new(BTreeMap::new()),
    };
    let tree = assemble_directory_tree(&recording)
        .map_err(|error| WriteError::Invalid(error.to_string()))?;
    let (revision, documents) = revision_of(&tree, reader)?;
    Ok(RevisionSnapshot {
        revision,
        documents,
        raw: recording.files.into_inner(),
    })
}

/// The revision of an assembled tree: its node files come from THAT tree, not from a second read, so the
/// revision and the documents of one answer describe one snapshot. Only the layout file is read here.
///
/// # Errors
/// A store that cannot read the layout file, or a tree that is not a marker-6 document.
pub fn tree_revision(tree: &ContractTree, reader: &impl TreeReader) -> Result<String, WriteError> {
    revision_of(tree, reader).map(|(revision, _)| revision)
}

fn revision_of(
    tree: &ContractTree,
    reader: &impl TreeReader,
) -> Result<(String, BTreeMap<String, Value>), WriteError> {
    let layout = reader
        .read(LAYOUT_FILE)
        .map_err(|failure| WriteError::Store(format!("{failure:?}")))?
        .map_or_else(
            || "none".to_owned(),
            |bytes| ContractDigest::of_bytes(&bytes).as_text().to_owned(),
        );
    let tree_digest = tree
        .revision()
        .as_ref()
        .map(|revision| revision.digest().as_text().to_owned())
        .unwrap_or_default();
    Ok((format!("{tree_digest}:{layout}"), tree.documents().clone()))
}

/// The revision that a caller reads before an edit, and the documents it shows.
///
/// # Errors
/// A tree that does not assemble, or a store that cannot read.
#[cfg(test)]
pub(super) fn read_revision(store: &impl ContractStore) -> Result<String, WriteError> {
    revision(store).map(|(revision, _)| revision)
}
