// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bounded contract reads and writes relative to open directory handles on Unix.
//!
//! **Threat model of the write.** Every ArchKeel writer (Studio, the command line, MCP) goes through the one
//! Contract Writer and takes the one advisory lock, so these writers are serialized. A process that ignores the
//! lock and can rename directories inside the repository already holds the file privileges of the user: moving
//! a directory gives it no capability that it lacks. The checks before the rename protect against stale or
//! hostile EDIT INPUT (a path, a link, a changed target) and against accidental moves. They do not protect
//! against a local actor of the same privilege, and POSIX has no primitive that makes the path check and the
//! rename one step (macOS has no `RESOLVE_BENEATH`). After the rename the store checks that the file is
//! reachable by its path from the root with the same identity, and reports a named error when it is not: a
//! success is never reported for a file that went elsewhere. A rewrite of the same inode that restores its size
//! and modification time is caught only for writers that respect the lock. The lock is advisory: this module
//! claims no protection against a hostile process that ignores it. When a write may already have happened
//! (`Misplaced`, `Residue`), the error says so; it never claims that nothing was written.

use std::cell::Cell;
use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::OwnedFd;
use std::path::Component;
use std::sync::atomic::{AtomicU64, Ordering};

use rustix::fs::{
    flock, fstat, mkdirat, open, openat, renameat, statat, unlinkat, AtFlags, Dir, FileType,
    FlockOperation, Mode, OFlags, CWD,
};
use rustix::io::Errno;

use archkeel_source::paths::{is_cache_tag, CACHE_SIGNATURE, CACHE_TAG};

use crate::repository_root::{relative, DirectoryReadError, Root, MAX_ENTRIES};

use DirectoryReadError::{Changed, Escape, Leftover, Misplaced, Residue, TooMany, Unreadable};

const DIR_FLAGS: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);

/// Controlled directory reads for one operation on Unix, with cumulative entry and byte limits.
pub(crate) struct UnixDirectories {
    root: Root,
    handle: OwnedFd,
    entries_left: Cell<usize>,
    bytes_left: Cell<u64>,
}

impl UnixDirectories {
    pub(crate) fn new(root: Root, bytes: u64) -> Result<Self, DirectoryReadError> {
        let mut handle = open("/", DIR_FLAGS, Mode::empty()).map_err(|_| Unreadable)?;
        for component in root.path().components() {
            match component {
                Component::RootDir => {}
                Component::Normal(name) => {
                    handle =
                        openat(&handle, name, DIR_FLAGS, Mode::empty()).map_err(directory_error)?;
                }
                _ => return Err(Escape),
            }
        }
        Ok(Self {
            root,
            handle,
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
        let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK;
        let handle = match openat(&dir, name, flags, Mode::empty()) {
            Ok(handle) => handle,
            Err(Errno::NOENT) => return Ok(None),
            Err(Errno::LOOP) => return Err(Escape),
            Err(_) => return Err(Unreadable),
        };
        let file = File::from(handle);
        if !file.metadata().map_err(|_| Unreadable)?.is_file() {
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

    /// Hold the one advisory lock of the contract root while `work` runs. Every writer of the contract takes
    /// it, so two edits do not interleave. The lock is `flock` on the open root directory: no lock file exists,
    /// so nothing is created in the repository and no ignore rule is needed. Each store opens its own root
    /// handle, so two stores conflict. The lock is advisory: a process that does not ask for it is not stopped.
    pub(crate) fn exclusive<T>(&self, work: impl FnOnce() -> T) -> Result<T, DirectoryReadError> {
        flock(&self.handle, FlockOperation::LockExclusive).map_err(|_| Unreadable)?;
        let result = work();
        // The lock also ends when the handle closes; an explicit release lets this store lock again.
        let _ = flock(&self.handle, FlockOperation::Unlock);
        Ok(result)
    }

    /// Run a read of the contract under the advisory lock, so a cooperative writer cannot change the files
    /// between its reads. The platforms without the lock run the same read unguarded (`repository_directory.rs`).
    pub(crate) fn guarded<T>(&self, work: impl FnOnce() -> T) -> Result<T, DirectoryReadError> {
        self.exclusive(work)
    }

    /// Replace or create a regular file below the root. Each parent directory is opened, or created, through
    /// the handle of the one before it, so no link is followed. The bytes go to a new temporary file with a
    /// unique name in the same directory and are flushed. Before the rename the whole chain is checked
    /// again: the root must still be the contract root, and each directory must still be the entry that
    /// its parent names; the target must be the file that the writer saw. The rename then replaces the
    /// target: a reader sees the old file or the new one. Several files are not one transaction.
    ///
    /// Limit: between the last check and the rename another process, which does not take the lock, can
    /// still move a directory. The check narrows that window; it does not close it.
    pub(crate) fn write(&self, path: &str, bytes: &[u8]) -> Result<(), DirectoryReadError> {
        self.write_with(
            path,
            bytes,
            #[cfg(test)]
            None,
        )
    }

    fn write_with(
        &self,
        path: &str,
        bytes: &[u8],
        #[cfg(test)] fault: Option<Fault<'_>>,
    ) -> Result<(), DirectoryReadError> {
        if path.is_empty() || !relative(path) {
            return Err(Escape);
        }
        let (parent, name) = path.rsplit_once('/').unwrap_or(("", path));
        let root = openat(&self.handle, ".", DIR_FLAGS, Mode::empty()).map_err(directory_error)?;
        let mut chain: Vec<Step> = Vec::new();
        let mut temp: Option<String> = None;
        let attempt = self.attempt(
            &root,
            (parent, name),
            bytes,
            (&mut chain, &mut temp),
            #[cfg(test)]
            fault,
        );
        let id = match attempt {
            Ok(id) => id,
            Err(error) => {
                // Nothing replaced the target. Remove what this call made, and only that: the temporary file
                // and the directories that it created. `refused` is told only when the tree is as it was.
                return match undo(&root, &chain, temp.as_deref()) {
                    Ok(()) => Err(error),
                    Err(()) => Err(Residue),
                };
            }
        };
        self.is_at_its_path(path, id)?;
        // The write is done. Earlier temporaries of this file are garbage: remove them now, and report a failure.
        let dir = chain.last().map_or(&root, |step| &step.handle);
        clear_stale_temporaries(dir, name).map_err(|_| Leftover)
    }

    /// Everything up to the rename. The caller keeps `chain` and `temp`, so it can undo them on a failure.
    fn attempt(
        &self,
        root: &OwnedFd,
        (parent, name): (&str, &str),
        bytes: &[u8],
        (chain, temp): (&mut Vec<Step>, &mut Option<String>),
        #[cfg(test)] fault: Option<Fault<'_>>,
    ) -> Result<(u64, u64), DirectoryReadError> {
        for part in parent.split('/').filter(|part| !part.is_empty()) {
            let above = chain.last().map_or(root, |step| &step.handle);
            let (handle, created) = open_or_make(above, part)?;
            let id = identity(&handle)?;
            chain.push(Step {
                handle,
                name: part.to_owned(),
                id,
                created,
            });
        }
        let dir = chain.last().map_or(root, |step| &step.handle);
        let seen = target_state(dir, name)?;
        let name_of_temp = unique_temporary(name);
        let flags =
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let handle = openat(dir, &name_of_temp, flags, Mode::from_bits_truncate(0o644))
            .map_err(|_| Unreadable)?;
        *temp = Some(name_of_temp.clone());
        let mut file = File::from(handle);
        #[cfg(test)]
        if matches!(fault, Some(Fault::Write)) {
            return Err(Unreadable);
        }
        file.write_all(bytes)
            .and_then(|()| file.sync_all())
            .map_err(|_| Unreadable)?;
        let id = identity_of(&file)?;
        #[cfg(test)]
        if let Some(Fault::BeforeCheck(action)) = fault {
            action();
        }
        self.chain_is_intact(root, chain)?;
        if target_state(dir, name)? != seen {
            return Err(Changed);
        }
        #[cfg(test)]
        if let Some(Fault::BeforeRename(action)) = fault {
            action();
        }
        renameat(dir, &name_of_temp, dir, name).map_err(|_| Unreadable)?;
        Ok(id)
    }

    /// After the rename: the file is reachable by its path from the root, with the identity that was written.
    fn is_at_its_path(&self, path: &str, id: (u64, u64)) -> Result<(), DirectoryReadError> {
        let (parent, name) = path.rsplit_once('/').unwrap_or(("", path));
        let reached = self
            .directory(parent)
            .and_then(|dir| statat(&dir, name, AtFlags::SYMLINK_NOFOLLOW).map_err(|_| Misplaced));
        match reached {
            Ok(stat) if stat_id(&stat) == id => Ok(()),
            _ => Err(Misplaced),
        }
    }

    /// The root is still the contract root, and each directory is still the entry that its parent names.
    fn chain_is_intact(&self, root: &OwnedFd, chain: &[Step]) -> Result<(), DirectoryReadError> {
        let named = statat(CWD, self.root.path(), AtFlags::SYMLINK_NOFOLLOW).map_err(|_| Escape)?;
        if stat_id(&named) != identity(root)? {
            return Err(Escape);
        }
        let mut above = root;
        for step in chain {
            let entry =
                statat(above, step.name.as_str(), AtFlags::SYMLINK_NOFOLLOW).map_err(|_| Escape)?;
            if stat_id(&entry) != step.id {
                return Err(Escape);
            }
            above = &step.handle;
        }
        Ok(())
    }

    /// List immediate real directories as repository-relative paths. `""` names the root.
    pub(crate) fn child_dirs(&self, path: &str) -> Result<Vec<String>, DirectoryReadError> {
        let handle = self.directory(path)?;
        let mut entries = Dir::read_from(&handle).map_err(|_| Unreadable)?;
        let mut children = Vec::new();
        while let Some(entry) = entries.read() {
            let entry = entry.map_err(|_| Unreadable)?;
            let name = entry.file_name();
            if matches!(name.to_bytes(), b"." | b"..") {
                continue;
            }
            let left = self.entries_left.get().checked_sub(1).ok_or(TooMany)?;
            self.entries_left.set(left);
            let stat = statat(&handle, name, AtFlags::SYMLINK_NOFOLLOW).map_err(|_| Unreadable)?;
            if FileType::from_raw_mode(stat.st_mode) != FileType::Directory
                || name.to_bytes() == b".git"
            {
                continue;
            }
            let dir_name = name.to_str().map_err(|_| Unreadable)?;
            if !has_valid_cache_tag(&handle, name) {
                children.push(archkeel_source::paths::join(path, dir_name));
            }
        }
        Ok(children)
    }

    fn directory(&self, path: &str) -> Result<OwnedFd, DirectoryReadError> {
        self.open_directory(path)?.ok_or(Unreadable)
    }

    fn open_directory(&self, path: &str) -> Result<Option<OwnedFd>, DirectoryReadError> {
        if !path.is_empty() && !relative(path) {
            return Err(Escape);
        }
        let mut handle =
            openat(&self.handle, ".", DIR_FLAGS, Mode::empty()).map_err(directory_error)?;
        for name in path.split('/').filter(|name| !name.is_empty()) {
            handle = match openat(&handle, name, DIR_FLAGS, Mode::empty()) {
                Ok(next) => next,
                Err(Errno::NOENT) => return Ok(None),
                Err(error) => return Err(directory_error(error)),
            };
        }
        Ok(Some(handle))
    }
}

static TEMPORARIES: AtomicU64 = AtomicU64::new(0);

/// Open the child directory, or make it. `true` when this call made it.
fn open_or_make(above: &OwnedFd, part: &str) -> Result<(OwnedFd, bool), DirectoryReadError> {
    match openat(above, part, DIR_FLAGS, Mode::empty()) {
        Ok(handle) => return Ok((handle, false)),
        Err(Errno::NOENT) => {}
        Err(error) => return Err(directory_error(error)),
    }
    mkdirat(above, part, Mode::from_bits_truncate(0o755)).map_err(|_| Unreadable)?;
    match openat(above, part, DIR_FLAGS, Mode::empty()) {
        Ok(handle) => Ok((handle, true)),
        Err(error) => {
            // A directory that this call made and cannot open is removed again.
            let _ = unlinkat(above, part, AtFlags::REMOVEDIR);
            Err(directory_error(error))
        }
    }
}

/// One directory of the chain from the root to the parent of the target.
struct Step {
    handle: OwnedFd,
    name: String,
    id: (u64, u64),
    /// True when this call made the directory.
    created: bool,
}

/// Remove the temporary file and the directories that this call created, deepest first. Never an existing one.
fn undo(root: &OwnedFd, chain: &[Step], temp: Option<&str>) -> Result<(), ()> {
    let dir = chain.last().map_or(root, |step| &step.handle);
    if let Some(temp) = temp {
        unlinkat(dir, temp, AtFlags::empty()).map_err(|_| ())?;
    }
    for (at, step) in chain.iter().enumerate().rev() {
        if step.created {
            let above = if at == 0 { root } else { &chain[at - 1].handle };
            unlinkat(above, step.name.as_str(), AtFlags::REMOVEDIR).map_err(|_| ())?;
        }
    }
    Ok(())
}

fn wide<T: TryInto<u64>>(value: T) -> u64 {
    value.try_into().unwrap_or(0)
}

fn stat_id(stat: &rustix::fs::Stat) -> (u64, u64) {
    (wide(stat.st_dev), wide(stat.st_ino))
}

fn identity_of(file: &File) -> Result<(u64, u64), DirectoryReadError> {
    file.metadata()
        .map(|meta| {
            use std::os::unix::fs::MetadataExt;
            (meta.dev(), meta.ino())
        })
        .map_err(|_| Unreadable)
}

fn identity(handle: &OwnedFd) -> Result<(u64, u64), DirectoryReadError> {
    fstat(handle)
        .map(|stat| stat_id(&stat))
        .map_err(|_| Unreadable)
}

/// What the writer saw of the target: its identity, size and modification time.
#[derive(PartialEq, Eq)]
struct TargetState {
    id: (u64, u64),
    size: i128,
    modified: (i128, i128),
}

/// The state of the target, or `None` when it is absent.
fn target_state(dir: &OwnedFd, name: &str) -> Result<Option<TargetState>, DirectoryReadError> {
    match statat(dir, name, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(stat) => Ok(Some(TargetState {
            id: stat_id(&stat),
            size: i128::from(stat.st_size),
            modified: (i128::from(stat.st_mtime), i128::from(stat.st_mtime_nsec)),
        })),
        Err(Errno::NOENT) => Ok(None),
        Err(_) => Err(Unreadable),
    }
}

/// A name that no other write uses: the process, a counter and the clock.
fn unique_temporary(name: &str) -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let count = TEMPORARIES.fetch_add(1, Ordering::Relaxed);
    format!(".{name}.tmp-{}-{count}-{nanos}", std::process::id())
}

/// Remove the temporary files of earlier writes of this file: the writer holds the lock, so none is live.
/// An error is reported, not ignored.
fn clear_stale_temporaries(dir: &OwnedFd, name: &str) -> Result<(), DirectoryReadError> {
    let prefix = format!(".{name}.tmp-");
    let mut entries = Dir::read_from(dir).map_err(|_| Unreadable)?;
    let mut stale = Vec::new();
    while let Some(entry) = entries.read() {
        let entry = entry.map_err(|_| Unreadable)?;
        if let Ok(found) = entry.file_name().to_str() {
            if found.starts_with(&prefix) {
                stale.push(found.to_owned());
            }
        }
    }
    for found in stale {
        unlinkat(dir, &found, AtFlags::empty()).map_err(|_| Residue)?;
    }
    Ok(())
}

fn directory_error(error: Errno) -> DirectoryReadError {
    match error {
        Errno::LOOP | Errno::NOTDIR => Escape,
        _ => Unreadable,
    }
}

fn has_valid_cache_tag(parent: &OwnedFd, name: &std::ffi::CStr) -> bool {
    // Open relative to `parent` with NOFOLLOW to preserve the directory-handle containment model
    // and reuse the AD-432 cache rule (`is_cache_tag`), failing closed on any error.
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK;
    let Ok(dir) = openat(parent, name, DIR_FLAGS, Mode::empty()) else {
        return false;
    };
    let Ok(fd) = openat(&dir, CACHE_TAG, flags, Mode::empty()) else {
        return false;
    };
    let mut file = File::from(fd);
    if !file.metadata().is_ok_and(|meta| meta.is_file()) {
        return false;
    }
    let mut start = [0u8; CACHE_SIGNATURE.len()];
    file.read_exact(&mut start).is_ok() && is_cache_tag(&start)
}

#[cfg(test)]
enum Fault<'a> {
    Write,
    BeforeCheck(&'a dyn Fn()),
    BeforeRename(&'a dyn Fn()),
}

#[cfg(test)]
#[path = "../tests/unit/repository_directory_unix_tests.rs"]
mod tests;
