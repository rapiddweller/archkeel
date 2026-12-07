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

use super::{Root, MAX_ENTRIES};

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
    /// The write failed, and what it made (the temporary file or a directory) could not be removed.
    Residue,
    /// The rename succeeded, but the file is not at its path from the root: a directory moved in the window.
    Misplaced,
    /// The write is done; earlier temporary files of this file could not be removed.
    Leftover,
}

use DirectoryReadError::{Changed, Escape, Leftover, Misplaced, Residue, TooMany, Unreadable};

const DIR_FLAGS: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);

/// Controlled directory reads for one operation, with cumulative entry and byte limits.
pub struct ContractDirectories {
    root: Root,
    handle: OwnedFd,
    entries_left: Cell<usize>,
    bytes_left: Cell<u64>,
}

impl ContractDirectories {
    pub(super) fn new(root: Root, bytes: u64) -> Result<Self, DirectoryReadError> {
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

    /// The physical name of the repository root, when it has a directory name.
    pub fn root_name(&self) -> Option<&str> {
        self.root.path().file_name()?.to_str()
    }

    /// The observed Git head and dirty state. They do not authorize any file.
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
        let dir = self.directory(parent)?;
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
    pub fn exclusive<T>(&self, work: impl FnOnce() -> T) -> Result<T, DirectoryReadError> {
        flock(&self.handle, FlockOperation::LockExclusive).map_err(|_| Unreadable)?;
        let result = work();
        // The lock also ends when the handle closes; an explicit release lets this store lock again.
        let _ = flock(&self.handle, FlockOperation::Unlock);
        Ok(result)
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
    pub fn write(&self, path: &str, bytes: &[u8]) -> Result<(), DirectoryReadError> {
        self.write_with(path, bytes, (|| {}, || {}, false))
    }

    /// The write with its injection points: one before the check of the chain, one before the rename, and a
    /// failure of the data write itself (a full disk).
    fn write_with(
        &self,
        path: &str,
        bytes: &[u8],
        hooks: (impl FnOnce(), impl FnOnce(), bool),
    ) -> Result<(), DirectoryReadError> {
        if path.is_empty() || !relative(path) {
            return Err(Escape);
        }
        let (parent, name) = path.rsplit_once('/').unwrap_or(("", path));
        let root = openat(&self.handle, ".", DIR_FLAGS, Mode::empty()).map_err(directory_error)?;
        let mut chain: Vec<Step> = Vec::new();
        let mut temp: Option<String> = None;
        let attempt = self.attempt(&root, (parent, name), bytes, (&mut chain, &mut temp), hooks);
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
        (before_check, before_rename, fail_write): (impl FnOnce(), impl FnOnce(), bool),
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
        if fail_write {
            return Err(Unreadable);
        }
        file.write_all(bytes)
            .and_then(|()| file.sync_all())
            .map_err(|_| Unreadable)?;
        let id = identity_of(&file)?;
        before_check();
        self.chain_is_intact(root, chain)?;
        if target_state(dir, name)? != seen {
            return Err(Changed);
        }
        before_rename();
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
    pub fn child_dirs(&self, path: &str) -> Result<Vec<String>, DirectoryReadError> {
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
            if FileType::from_raw_mode(stat.st_mode) == FileType::Directory
                && name.to_bytes() != b".git"
            {
                children.push(child_path(path, name.to_str().map_err(|_| Unreadable)?));
            }
        }
        Ok(children)
    }

    fn directory(&self, path: &str) -> Result<OwnedFd, DirectoryReadError> {
        if !path.is_empty() && !relative(path) {
            return Err(Escape);
        }
        let mut handle =
            openat(&self.handle, ".", DIR_FLAGS, Mode::empty()).map_err(directory_error)?;
        for name in path.split('/').filter(|name| !name.is_empty()) {
            handle = openat(&handle, name, DIR_FLAGS, Mode::empty()).map_err(directory_error)?;
        }
        Ok(handle)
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

fn relative(path: &str) -> bool {
    !path.contains(['\0', '\\', ':'])
        && path.split('/').all(|part| !matches!(part, "" | "." | ".."))
}

fn child_path(path: &str, name: &str) -> String {
    if path.is_empty() {
        name.to_owned()
    } else {
        format!("{path}/{name}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repository::tests::scratch;
    #[cfg(target_os = "linux")]
    use std::ffi::OsStr;
    use std::fs;
    #[cfg(target_os = "linux")]
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::symlink;

    #[test]
    #[cfg(target_os = "linux")]
    fn non_utf8_files_do_not_block_directory_discovery() {
        let root = scratch("contract-non-utf8-file");
        fs::write(root.join(OsStr::from_bytes(b"file-\xff")), b"data").unwrap();
        fs::create_dir(root.join("child")).unwrap();
        let files =
            ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 1024).unwrap();
        assert_eq!(files.child_dirs(""), Ok(vec!["child".to_owned()]));
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn non_utf8_directories_are_not_silently_omitted() {
        let root = scratch("contract-non-utf8-directory");
        fs::create_dir(root.join(OsStr::from_bytes(b"dir-\xff"))).unwrap();
        let files =
            ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 1024).unwrap();
        assert_eq!(files.child_dirs(""), Err(Unreadable));
    }

    #[test]
    fn root_handle_does_not_follow_a_replacement() {
        let holder = scratch("contract-handle-root");
        let root = holder.join("repo");
        let outside = scratch("contract-handle-outside");
        fs::create_dir(&root).unwrap();
        fs::write(root.join("node"), "inside").unwrap();
        fs::write(outside.join("node"), "outside").unwrap();
        let files =
            ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 1024).unwrap();
        let moved = holder.join("moved");
        fs::rename(&root, &moved).unwrap();
        symlink(&outside, &root).unwrap();
        assert_eq!(files.read("node"), Ok(Some(b"inside".to_vec())));
    }

    #[test]
    fn reads_and_listings_share_their_budgets() {
        let root = scratch("contract-handle-budget");
        fs::create_dir(root.join("child")).unwrap();
        fs::write(root.join("child/a"), "123").unwrap();
        fs::write(root.join("child/b"), "456").unwrap();
        let files = ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 5).unwrap();
        assert_eq!(files.child_dirs(""), Ok(vec!["child".to_owned()]));
        assert_eq!(files.read("child/missing"), Ok(None));
        assert_eq!(files.read("child/a"), Ok(Some(b"123".to_vec())));
        assert_eq!(files.read("child/b"), Err(TooMany));
        files.entries_left.set(0);
        assert_eq!(files.child_dirs(""), Err(TooMany));
    }

    #[test]
    fn directory_and_file_links_are_refused() {
        let root = scratch("contract-handle-links");
        let outside = scratch("contract-handle-links-outside");
        fs::write(outside.join("node"), "outside").unwrap();
        symlink(&outside, root.join("alias")).unwrap();
        symlink(outside.join("node"), root.join("node")).unwrap();
        let files =
            ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 1024).unwrap();
        assert_eq!(files.read("alias/node"), Err(Escape));
        assert_eq!(files.read("node"), Err(Escape));
        assert_eq!(files.read("../node"), Err(Escape));
        assert!(files.child_dirs("").unwrap().is_empty());
    }

    #[test]
    fn replacing_an_open_child_does_not_redirect_its_handle() {
        let root = scratch("contract-handle-child");
        let outside = scratch("contract-handle-child-outside");
        fs::create_dir(root.join("child")).unwrap();
        fs::write(root.join("child/node"), "inside").unwrap();
        fs::write(outside.join("node"), "outside").unwrap();
        let files =
            ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 1024).unwrap();
        let child = files.directory("child").unwrap();
        fs::rename(root.join("child"), root.join("moved")).unwrap();
        symlink(&outside, root.join("child")).unwrap();
        let fd = openat(
            &child,
            "node",
            OFlags::RDONLY | OFlags::NOFOLLOW,
            Mode::empty(),
        )
        .unwrap();
        let mut contents = String::new();
        File::from(fd).read_to_string(&mut contents).unwrap();
        assert_eq!(contents, "inside");
        assert_eq!(files.read("child/node"), Err(Escape));
    }

    #[test]
    fn an_open_child_that_moves_outside_the_repository_before_the_rename_refuses_the_write() {
        let holder = scratch("contract-write-move");
        let root = holder.join("repo");
        let outside = holder.join("outside");
        fs::create_dir(&root).unwrap();
        fs::create_dir(&outside).unwrap();
        fs::create_dir(root.join("child")).unwrap();
        let files =
            ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 1024).unwrap();
        let moved = files.write_with(
            "child/node",
            b"outside",
            (
                || {
                    fs::rename(root.join("child"), outside.join("child")).unwrap();
                },
                || {},
                false,
            ),
        );
        assert_eq!(moved, Err(Escape));
        assert!(
            !outside.join("child/node").exists(),
            "the file was renamed outside"
        );
        let leftovers: Vec<_> = fs::read_dir(outside.join("child")).unwrap().collect();
        assert!(
            leftovers.is_empty(),
            "the temporary file stays in the moved directory: {leftovers:?}"
        );
    }

    #[test]
    fn a_directory_moved_after_the_check_is_reported_after_the_rename_never_as_a_success() {
        let holder = scratch("contract-write-after");
        let root = holder.join("repo");
        let outside = holder.join("outside");
        fs::create_dir(&root).unwrap();
        fs::create_dir(&outside).unwrap();
        fs::create_dir(root.join("child")).unwrap();
        fs::write(root.join("keep"), "kept").unwrap();
        let files =
            ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 1024).unwrap();
        let moved = files.write_with(
            "child/node",
            b"data",
            (
                || {},
                || fs::rename(root.join("child"), outside.join("child")).unwrap(),
                false,
            ),
        );
        assert_eq!(moved, Err(Misplaced));
        // The file went to the moved directory, outside the root; the root has nothing of it.
        assert_eq!(fs::read(outside.join("child/node")).unwrap(), b"data");
        assert!(!root.join("child").exists());
        assert_eq!(fs::read(root.join("keep")).unwrap(), b"kept");
        let names: Vec<_> = fs::read_dir(&root)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names.len(), 1, "{names:?}");
    }

    #[test]
    fn a_root_that_is_replaced_by_a_link_before_the_rename_refuses_the_write() {
        let holder = scratch("contract-write-root");
        let root = holder.join("repo");
        let outside = holder.join("outside");
        fs::create_dir(&root).unwrap();
        fs::create_dir(&outside).unwrap();
        let files =
            ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 1024).unwrap();
        let moved = files.write_with(
            "node",
            b"x",
            (
                || {
                    fs::rename(&root, holder.join("moved")).unwrap();
                    symlink(&outside, &root).unwrap();
                },
                || {},
                false,
            ),
        );
        assert_eq!(moved, Err(Escape));
        assert!(!outside.join("node").exists());
    }

    #[test]
    fn a_target_that_changes_between_the_read_and_the_rename_refuses_the_write() {
        let root = scratch("contract-write-target");
        fs::write(root.join("node"), "one").unwrap();
        let files =
            ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 1024).unwrap();
        let moved = files.write_with(
            "node",
            b"mine",
            (
                || fs::write(root.join("node"), "another writer").unwrap(),
                || {},
                false,
            ),
        );
        assert_eq!(moved, Err(Changed));
        assert_eq!(fs::read(root.join("node")).unwrap(), b"another writer");
    }

    fn name_below(root: &std::path::Path, path: &std::path::Path) -> String {
        path.strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .into_owned()
    }

    fn read_if_file(path: &std::path::Path) -> Option<Vec<u8>> {
        path.is_file().then(|| fs::read(path).unwrap())
    }

    /// Every directory and file below `root`, with the bytes of each file.
    fn tree_of(root: &std::path::Path) -> Vec<(String, Option<Vec<u8>>)> {
        let mut found = Vec::new();
        let mut pending = vec![root.to_path_buf()];
        while let Some(dir) = pending.pop() {
            let paths: Vec<_> = fs::read_dir(&dir)
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .collect();
            for path in paths {
                let bytes = read_if_file(&path);
                found.push((name_below(root, &path), bytes.clone()));
                pending.extend(bytes.is_none().then_some(path));
            }
        }
        found.sort();
        found
    }

    #[test]
    fn a_failed_data_write_leaves_the_tree_exactly_as_it_was() {
        let root = scratch("contract-write-full-disk");
        fs::create_dir_all(root.join("a")).unwrap();
        fs::write(root.join("a/keep"), "kept").unwrap();
        fs::write(root.join(".node.tmp-1"), "an old temporary").unwrap();
        let before = tree_of(&root);
        let files =
            ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 1024).unwrap();
        // The directories `a/b/c` below the existing `a` are made, the temporary file is made, the data write fails.
        let failed = files.write_with("a/b/c/node", b"data", (|| {}, || {}, true));
        assert_eq!(failed, Err(Unreadable));
        assert_eq!(
            tree_of(&root),
            before,
            "refused is told only when the tree is byte-identical"
        );
    }

    #[test]
    fn a_failure_that_cannot_be_undone_is_not_a_refusal() {
        let root = scratch("contract-write-undo");
        let files =
            ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 1024).unwrap();
        let stranger = || {
            fs::write(root.join("made/stranger"), "x").unwrap();
            fs::write(root.join("made/node"), "another writer").unwrap();
        };
        // The target changes after the directory was made (the write fails with `Changed`), and another
        // process has put a file into the new directory: the writer cannot remove it, so it says so.
        let failed = files.write_with("made/node", b"data", (stranger, || {}, false));
        assert_eq!(failed, Err(Residue));
        assert!(
            root.join("made/stranger").exists(),
            "a file of another process is never removed"
        );
    }

    #[test]
    fn a_stale_temporary_does_not_block_a_write_and_is_removed() {
        let root = scratch("contract-write-stale");
        fs::write(root.join(".node.tmp-1"), "left by a crash").unwrap();
        fs::write(root.join(".node.tmp-4242-0-0"), "left by a crash").unwrap();
        fs::write(root.join(".other.tmp-1"), "another file").unwrap();
        let files =
            ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 1024).unwrap();
        files.write("node", b"new").unwrap();
        assert_eq!(fs::read(root.join("node")).unwrap(), b"new");
        let mut names: Vec<String> = fs::read_dir(&root)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(names, [".other.tmp-1", "node"]);
    }

    /// One writer of the lock test: it notes when it holds the lock and, if first, keeps it for a while.
    fn hold_the_lock(text: &str, order: &std::sync::Mutex<Vec<&'static str>>, first: bool) {
        let files = ContractDirectories::new(Root::of(text).unwrap(), 1024).unwrap();
        files
            .exclusive(|| {
                order
                    .lock()
                    .unwrap()
                    .push(if first { "first in" } else { "second in" });
                if first {
                    std::thread::sleep(std::time::Duration::from_millis(300));
                    order.lock().unwrap().push("first out");
                }
            })
            .unwrap();
    }

    #[test]
    fn the_lock_is_exclusive_and_creates_no_file() {
        let root = scratch("contract-write-lock");
        let text = root.to_str().unwrap().to_owned();
        let order = std::sync::Mutex::new(Vec::new());
        std::thread::scope(|scope| {
            scope.spawn(|| hold_the_lock(&text, &order, true));
            std::thread::sleep(std::time::Duration::from_millis(100));
            scope.spawn(|| hold_the_lock(&text, &order, false));
        });
        assert_eq!(
            *order.lock().unwrap(),
            ["first in", "first out", "second in"]
        );
        let count = fs::read_dir(&root).unwrap().count();
        assert_eq!(count, 0, "the lock creates nothing in the repository");
    }

    #[test]
    fn a_write_replaces_a_file_and_creates_directories_without_leaving_a_temporary_file() {
        let root = scratch("contract-write");
        let files =
            ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 1024).unwrap();
        files.write("a/b/.archkeel.json", b"one").unwrap();
        files.write("a/b/.archkeel.json", b"two").unwrap();
        assert_eq!(fs::read(root.join("a/b/.archkeel.json")).unwrap(), b"two");
        let names: Vec<_> = fs::read_dir(root.join("a/b"))
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names.len(), 1, "{names:?}");
    }

    #[test]
    fn a_write_refuses_an_escape_and_does_not_follow_a_link() {
        let root = scratch("contract-write-link");
        let outside = scratch("contract-write-outside");
        symlink(&outside, root.join("link")).unwrap();
        fs::write(outside.join("target"), b"keep").unwrap();
        let files =
            ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 1024).unwrap();
        for path in ["../x", "a/../x", "/abs", "link/target", "a\\b", ""] {
            assert!(files.write(path, b"bad").is_err(), "{path}");
        }
        assert_eq!(fs::read(outside.join("target")).unwrap(), b"keep");
        // A link in the place of the file is replaced by a file; the link target is not written.
        symlink(outside.join("target"), root.join("node.json")).unwrap();
        files.write("node.json", b"new").unwrap();
        assert_eq!(fs::read(outside.join("target")).unwrap(), b"keep");
        assert_eq!(fs::read(root.join("node.json")).unwrap(), b"new");
    }
}
