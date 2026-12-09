// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bounded repository reads that do not follow links to directories or to files.

use std::cell::Cell;
use std::fs::{self, File, Metadata};
use std::io::{ErrorKind, Read};
use std::path::PathBuf;

use super::{local_path, Root, MAX_ENTRIES};

/// Why a controlled repository read failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirectoryReadError {
    /// The named path could not be read.
    Unreadable,
    /// The path escapes the root or follows a link.
    Escape,
    /// The read exceeds the repository work budget.
    TooMany,
    /// A write found the target or a parent directory changed between the check and the rename.
    Changed,
    /// The write failed, and the temporary file of the writer could not be removed.
    Residue,
    /// The rename succeeded, but the file is not at its path from the root.
    Misplaced,
    /// The write is done; earlier temporary files of this file could not be removed.
    Leftover,
}

use DirectoryReadError::{Escape, TooMany, Unreadable};

/// Controlled directory reads for one operation, with cumulative entry and byte limits.
pub struct ContractDirectories {
    root: Root,
    entries_left: Cell<usize>,
    bytes_left: Cell<u64>,
}

impl ContractDirectories {
    pub(super) fn new(root: Root, bytes: u64) -> Result<Self, DirectoryReadError> {
        Ok(Self {
            root,
            entries_left: Cell::new(MAX_ENTRIES),
            bytes_left: Cell::new(bytes),
        })
    }

    /// The physical name of the repository root, when it has a directory name.
    pub fn root_name(&self) -> Option<&str> {
        self.root.path().file_name()?.to_str()
    }

    /// The resolved canonical repository root owned by this directory handle.
    pub(crate) fn root(&self) -> &Root {
        &self.root
    }

    /// The observed Git head and dirty state, when available. They do not authorize any file.
    pub fn git_state(&self) -> (Option<String>, Option<bool>) {
        let path = self.root.path();
        if crate::git::root(path).is_err() {
            return (None, None);
        }
        (crate::git::head(path).ok(), crate::git::dirty(path).ok())
    }

    /// Read a regular file. Only a missing file gives `None`.
    pub fn read(&self, path: &str) -> Result<Option<Vec<u8>>, DirectoryReadError> {
        if path.is_empty() || !relative(path) {
            return Err(Escape);
        }
        let (parent, name) = path.rsplit_once('/').unwrap_or(("", path));
        let target = self.directory(parent)?.join(name);
        let before = match fs::symlink_metadata(&target) {
            Ok(data) => data,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(Unreadable),
        };
        if before.file_type().is_symlink() {
            return Err(Escape);
        }
        if !before.is_file() {
            return Err(Unreadable);
        }
        let file = File::open(&target).map_err(|_| Unreadable)?;
        let after = file.metadata().map_err(|_| Unreadable)?;
        self.check_identity(&target)?;
        if !after.is_file() || !same_file(&before, &after) {
            return Err(Unreadable);
        }
        let limit = self.bytes_left.get();
        let mut bytes = Vec::new();
        file.take(limit.saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(|_| Unreadable)?;
        let left = limit.checked_sub(bytes.len() as u64).ok_or(TooMany)?;
        self.bytes_left.set(left);
        Ok(Some(bytes))
    }

    /// Contract writes need open directory handles and a lock; this platform has none in this build.
    pub fn exclusive<T>(&self, _work: impl FnOnce() -> T) -> Result<T, DirectoryReadError> {
        Err(Unreadable)
    }

    /// Run a read of the contract. This platform has no advisory lock and no writer in this build (every write
    /// is refused), so no cooperative writer exists to exclude: the read runs unguarded. The Unix store holds
    /// the lock here; the revision of the answer comes from the same assembled tree on both (AD-3405).
    pub fn guarded<T>(&self, work: impl FnOnce() -> T) -> Result<T, DirectoryReadError> {
        Ok(work())
    }

    /// Contract writes need open directory handles; this platform has none in this build.
    pub fn write(&self, _path: &str, _bytes: &[u8]) -> Result<(), DirectoryReadError> {
        Err(Unreadable)
    }

    /// List immediate real directories as repository-relative paths. `""` names the root.
    pub fn child_dirs(&self, dir: &str) -> Result<Vec<String>, DirectoryReadError> {
        let path = self.directory(dir)?;
        let mut children = Vec::new();
        let prefix = if dir.is_empty() {
            String::new()
        } else {
            format!("{dir}/")
        };
        for entry in fs::read_dir(&path).map_err(|_| Unreadable)? {
            let left = self.entries_left.get().checked_sub(1).ok_or(TooMany)?;
            self.entries_left.set(left);
            let entry = entry.map_err(|_| Unreadable)?;
            if entry.file_type().map_err(|_| Unreadable)?.is_dir() && entry.file_name() != ".git" {
                let name = entry.file_name().into_string().map_err(|_| Unreadable)?;
                children.push(format!("{prefix}{name}"));
            }
        }
        self.check_identity(&path)?;
        Ok(children)
    }

    fn directory(&self, relative_path: &str) -> Result<PathBuf, DirectoryReadError> {
        if !relative_path.is_empty() && !relative(relative_path) {
            return Err(Escape);
        }
        let path = self.root.path().join(relative_path);
        self.check_identity(&path)?;
        if !path.is_dir() {
            return Err(Unreadable);
        }
        Ok(path)
    }

    fn check_identity(&self, path: &std::path::Path) -> Result<(), DirectoryReadError> {
        let real = fs::canonicalize(path).map_err(|_| Unreadable)?;
        match local_path(&real) {
            Some(real) if real == path => Ok(()),
            _ => Err(Escape),
        }
    }
}

fn relative(path: &str) -> bool {
    !path.contains(['\0', '\\', ':'])
        && path.split('/').all(|part| !matches!(part, "" | "." | ".."))
}

#[cfg(unix)]
fn same_file(before: &Metadata, after: &Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    before.dev() == after.dev() && before.ino() == after.ino()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repository::tests::scratch;

    /// Codex #2507 P1. A contract read must run on a platform without the store lock; writes stay refused.
    #[cfg(not(unix))]
    #[test]
    fn a_read_runs_unguarded_and_a_write_is_still_refused_without_the_lock() {
        let root = scratch("contract-guard");
        let files = ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 5).unwrap();
        assert_eq!(files.guarded(|| 7), Ok(7));
        assert_eq!(files.exclusive(|| 7), Err(Unreadable));
        assert_eq!(files.write("a/node", b"x"), Err(Unreadable));
    }

    #[test]
    fn listings_return_direct_paths_and_reads_charge_the_shared_byte_limit() {
        let root = scratch("contract-directories");
        fs::create_dir_all(root.join("child/subdir")).unwrap();
        fs::create_dir(root.join(".git")).unwrap();
        fs::write(root.join("child/a"), "123").unwrap();
        fs::write(root.join("child/b"), "456").unwrap();
        let files = ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 5).unwrap();
        assert_eq!(files.child_dirs(""), Ok(vec!["child".to_owned()]));
        assert_eq!(
            files.child_dirs("child"),
            Ok(vec!["child/subdir".to_owned()])
        );
        assert_eq!(files.read("child/missing"), Ok(None));
        assert_eq!(files.read("child/a"), Ok(Some(b"123".to_vec())));
        assert_eq!(files.read("child/b"), Err(TooMany));
        assert_eq!(files.read("../escape"), Err(Escape));
        assert_eq!(files.read("child/subdir"), Err(Unreadable));
        files.entries_left.set(0);
        assert_eq!(files.child_dirs(""), Err(TooMany));
    }

    #[test]
    #[cfg(unix)]
    fn links_are_never_returned_as_directories_or_read_as_files() {
        let root = scratch("contract-dir-links");
        let outside = scratch("contract-outside");
        fs::create_dir(root.join("actual")).unwrap();
        fs::write(outside.join("file"), "outside").unwrap();
        fs::write(root.join("actual/file"), "inside").unwrap();
        std::os::unix::fs::symlink(outside.as_ref(), root.join("escape")).unwrap();
        std::os::unix::fs::symlink(root.join("actual"), root.join("alias")).unwrap();
        std::os::unix::fs::symlink(root.join("actual/file"), root.join("link")).unwrap();
        let files =
            ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 1024).unwrap();
        assert_eq!(files.child_dirs(""), Ok(vec!["actual".to_owned()]));
        assert_eq!(files.child_dirs("escape"), Err(Escape));
        assert_eq!(files.read("escape/file"), Err(Escape));
        assert_eq!(files.read("alias/file"), Err(Escape));
        assert_eq!(files.read("link"), Err(Escape));
    }
}

#[cfg(not(unix))]
fn same_file(before: &Metadata, after: &Metadata) -> bool {
    before.len() == after.len() && before.modified().ok() == after.modified().ok()
}
