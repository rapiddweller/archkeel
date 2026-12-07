// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Codex #2499: the read budget after a commit, and the snapshot of a revision. Child of the writer tests.

use super::tests::{node, repository, Memory};
use super::*;
use crate::policy::{assemble_directory_tree, ReadFailure};

/// Counts the reads, and refuses every read after `limit`: the shared read budget of one writer.
struct Budget<'a> {
    inner: &'a Memory,
    reads: std::cell::Cell<usize>,
    limit: usize,
    at_write: std::cell::Cell<usize>,
}

impl TreeReader for Budget<'_> {
    fn read(&self, path: &str) -> Result<Option<Vec<u8>>, ReadFailure> {
        self.reads.set(self.reads.get() + 1);
        if self.reads.get() > self.limit {
            return Err(ReadFailure::Unreadable);
        }
        self.inner.read(path)
    }

    fn child_dirs(&self, dir: &str) -> Result<Vec<String>, ReadFailure> {
        self.reads.set(self.reads.get() + 1);
        if self.reads.get() > self.limit {
            return Err(ReadFailure::Unreadable);
        }
        self.inner.child_dirs(dir)
    }
}

impl ContractStore for Budget<'_> {
    fn write(&self, path: &str, bytes: &[u8]) -> Result<(), WriteFailure> {
        self.at_write.set(self.reads.get());
        self.inner.write(path, bytes)
    }

    fn exclusive<T>(&self, work: impl FnOnce() -> T) -> Result<T, WriteFailure> {
        Ok(work())
    }
}

/// Codex #2499 P2: the reads after a commit must not decide whether a written edit looks failed.
#[test]
fn an_edit_that_used_all_the_read_budget_before_the_write_is_still_applied() {
    let edit =
        json!({"op": "add_responsibility", "component": "eval", "text": "Hold it."}).to_string();
    let measuring = repository(None);
    let counted = Budget {
        inner: &measuring,
        reads: 0.into(),
        limit: usize::MAX,
        at_write: 0.into(),
    };
    let revision = read_revision(&measuring).unwrap();
    edit_contract(&counted, &revision, edit.as_bytes()).unwrap();
    let before_write = counted.at_write.get();
    assert!(before_write > 0 && counted.reads.get() >= before_write);
    let store = repository(None);
    let tight = Budget {
        inner: &store,
        reads: 0.into(),
        limit: before_write,
        at_write: 0.into(),
    };
    let done = edit_contract(&tight, &revision, edit.as_bytes());
    assert!(done.is_ok(), "the write happened: {done:?}");
    assert_eq!(done.unwrap().revision, read_revision(&store).unwrap());
}

/// Another writer replaces a node file when the layout file is read.
struct ChangesAtLayout<'a>(&'a Memory);

impl TreeReader for ChangesAtLayout<'_> {
    fn read(&self, path: &str) -> Result<Option<Vec<u8>>, ReadFailure> {
        if path == LAYOUT_FILE {
            self.0
                .files
                .borrow_mut()
                .insert(NODE_FILE.to_owned(), node("app-changed"));
        }
        self.0.read(path)
    }

    fn child_dirs(&self, dir: &str) -> Result<Vec<String>, ReadFailure> {
        self.0.child_dirs(dir)
    }
}

/// Codex #2499 P2: the revision of an answer is the revision of the tree that the answer shows.
#[test]
fn the_revision_of_an_answer_describes_the_tree_that_it_returns() {
    let store = repository(None);
    let tree = assemble_directory_tree(&store).unwrap();
    let revision = tree_revision(&tree, &ChangesAtLayout(&store)).unwrap();
    let digest = tree
        .revision()
        .as_ref()
        .unwrap()
        .digest()
        .as_text()
        .to_owned();
    assert!(revision.starts_with(&format!("{digest}:")), "{revision}");
    assert_ne!(
        read_revision(&store).unwrap(),
        revision,
        "the store moved on; the answer did not"
    );
}
