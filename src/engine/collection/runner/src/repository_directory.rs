// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bounded repository reads that do not follow links to directories or to files.

use std::cell::Cell;
use std::fs::{self, File, Metadata};
use std::io::{ErrorKind, Read};
use std::path::PathBuf;

use crate::repository_root::{local_path, relative, DirectoryReadError, Root, MAX_ENTRIES};

use DirectoryReadError::{Escape, TooMany, Unreadable};

/// Controlled directory reads for one operation on non-Unix platforms, with cumulative entry and byte limits.
pub(crate) struct FallbackDirectories {
    root: Root,
    entries_left: Cell<usize>,
    bytes_left: Cell<u64>,
}

impl FallbackDirectories {
    pub(crate) fn new(root: Root, bytes: u64) -> Result<Self, DirectoryReadError> {
        Ok(Self {
            root,
            entries_left: Cell::new(MAX_ENTRIES),
            bytes_left: Cell::new(bytes),
        })
    }

    /// The resolved canonical repository root owned by this directory handle.
    pub(crate) fn root(&self) -> &Root {
        &self.root
    }

    /// Read a regular file. Only a missing file gives `None`.
    pub(crate) fn read(&self, path: &str) -> Result<Option<Vec<u8>>, DirectoryReadError> {
        if path.is_empty() || !relative(path) {
            return Err(Escape);
        }
        let (parent, name) = path.rsplit_once('/').unwrap_or(("", path));
        let Some(dir) = self.open_directory(parent)? else {
            return Ok(None);
        };
        let target = dir.join(name);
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
    pub(crate) fn exclusive<T>(&self, _work: impl FnOnce() -> T) -> Result<T, DirectoryReadError> {
        Err(Unreadable)
    }

    /// Run a read of the contract. This platform has no advisory lock and no writer in this build (every write
    /// is refused), so no cooperative writer exists to exclude: the read runs unguarded. The Unix store holds
    /// the lock here; the revision of the answer comes from the same assembled tree on both (AD-3405).
    pub(crate) fn guarded<T>(&self, work: impl FnOnce() -> T) -> Result<T, DirectoryReadError> {
        Ok(work())
    }

    /// Contract writes need open directory handles; this platform has none in this build.
    pub(crate) fn write(&self, _path: &str, _bytes: &[u8]) -> Result<(), DirectoryReadError> {
        Err(Unreadable)
    }

    /// List immediate real directories as repository-relative paths. `""` names the root.
    pub(crate) fn child_dirs(&self, dir: &str) -> Result<Vec<String>, DirectoryReadError> {
        let path = self.directory(dir)?;
        let mut children = Vec::new();
        for entry in fs::read_dir(&path).map_err(|_| Unreadable)? {
            let left = self.entries_left.get().checked_sub(1).ok_or(TooMany)?;
            self.entries_left.set(left);
            let entry = entry.map_err(|_| Unreadable)?;
            if entry.file_type().map_err(|_| Unreadable)?.is_dir() && entry.file_name() != ".git" {
                let name = entry.file_name().into_string().map_err(|_| Unreadable)?;
                if !crate::repository::is_cache(&path.join(&name)) {
                    children.push(archkeel_source::paths::join(dir, &name));
                }
            }
        }
        self.check_identity(&path)?;
        Ok(children)
    }

    fn directory(&self, relative_path: &str) -> Result<PathBuf, DirectoryReadError> {
        self.open_directory(relative_path)?.ok_or(Unreadable)
    }

    fn open_directory(&self, relative_path: &str) -> Result<Option<PathBuf>, DirectoryReadError> {
        if !relative_path.is_empty() && !relative(relative_path) {
            return Err(Escape);
        }
        let mut path = self.root.path().to_path_buf();
        for name in relative_path.split('/').filter(|name| !name.is_empty()) {
            path.push(name);
            match fs::symlink_metadata(&path) {
                Ok(meta) if meta.file_type().is_symlink() => return Err(Escape),
                Ok(meta) if !meta.is_dir() => return Err(Unreadable),
                Ok(_) => {}
                Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
                Err(_) => return Err(Unreadable),
            }
        }
        self.check_identity(&path)?;
        Ok(Some(path))
    }

    fn check_identity(&self, path: &std::path::Path) -> Result<(), DirectoryReadError> {
        let real = fs::canonicalize(path).map_err(|_| Unreadable)?;
        match local_path(&real) {
            Some(real) if real == path => Ok(()),
            _ => Err(Escape),
        }
    }
}

#[cfg(unix)]
fn same_file(before: &Metadata, after: &Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    before.dev() == after.dev() && before.ino() == after.ino()
}

#[cfg(test)]
#[path = "../tests/unit/repository_directory_tests.rs"]
mod tests;

#[cfg(not(unix))]
fn same_file(before: &Metadata, after: &Metadata) -> bool {
    before.len() == after.len() && before.modified().ok() == after.modified().ok()
}
