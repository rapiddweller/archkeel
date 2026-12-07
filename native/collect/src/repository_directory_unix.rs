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
    /// The write failed, and the temporary file of the writer could not be removed.
    Residue,
    /// The rename succeeded, but the file is not at its path from the root: a directory moved in the window.
    Misplaced,
}

use DirectoryReadError::{Changed, Escape, Misplaced, Residue, TooMany, Unreadable};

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
    /// it, so two edits do not interleave. The lock file `.archkeel.lock` is not a contract file: no
    /// revision reads it. The lock is advisory: a process that does not ask for it is not stopped.
    pub fn exclusive<T>(&self, work: impl FnOnce() -> T) -> Result<T, DirectoryReadError> {
        let flags = OFlags::RDWR | OFlags::CREATE | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        // Two processes that create the same lock file at once can see `ENOENT` on some systems: try again.
        let mut attempts = 0;
        let handle = loop {
            match openat(
                &self.handle,
                LOCK_FILE,
                flags,
                Mode::from_bits_truncate(0o644),
            ) {
                Ok(handle) => break handle,
                Err(Errno::NOENT) if attempts < 100 => attempts += 1,
                Err(error) => return Err(directory_error(error)),
            }
        };
        flock(&handle, FlockOperation::LockExclusive).map_err(|_| Unreadable)?;
        let result = work();
        drop(handle);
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
        self.write_with(path, bytes, (|| {}, || {}))
    }

    fn write_with(
        &self,
        path: &str,
        bytes: &[u8],
        (before_check, before_rename): (impl FnOnce(), impl FnOnce()),
    ) -> Result<(), DirectoryReadError> {
        if path.is_empty() || !relative(path) {
            return Err(Escape);
        }
        let (parent, name) = path.rsplit_once('/').unwrap_or(("", path));
        let root = openat(&self.handle, ".", DIR_FLAGS, Mode::empty()).map_err(directory_error)?;
        let mut chain: Vec<(OwnedFd, &str, (u64, u64))> = Vec::new();
        for part in parent.split('/').filter(|part| !part.is_empty()) {
            let above = chain.last().map_or(&root, |(handle, _, _)| handle);
            let handle = match openat(above, part, DIR_FLAGS, Mode::empty()) {
                Ok(handle) => handle,
                Err(Errno::NOENT) => {
                    mkdirat(above, part, Mode::from_bits_truncate(0o755))
                        .map_err(|_| Unreadable)?;
                    openat(above, part, DIR_FLAGS, Mode::empty()).map_err(directory_error)?
                }
                Err(error) => return Err(directory_error(error)),
            };
            let id = identity(&handle)?;
            chain.push((handle, part, id));
        }
        let dir = chain.last().map_or(&root, |(handle, _, _)| handle);
        clear_stale_temporaries(dir, name)?;
        let seen = target_state(dir, name)?;
        let temp = unique_temporary(name);
        let flags =
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let handle =
            openat(dir, &temp, flags, Mode::from_bits_truncate(0o644)).map_err(|_| Unreadable)?;
        let mut file = File::from(handle);
        let written = file
            .write_all(bytes)
            .and_then(|()| file.sync_all())
            .map_err(|_| Unreadable);
        let written_id = written.and_then(|()| identity_of(&file));
        before_check();
        let result = written_id.and_then(|id| {
            self.chain_is_intact(&root, &chain)?;
            (target_state(dir, name)? == seen)
                .then_some(())
                .ok_or(Changed)?;
            before_rename();
            renameat(dir, &temp, dir, name).map_err(|_| Unreadable)?;
            Ok(id)
        });
        match result {
            Ok(id) => self.is_at_its_path(path, id),
            Err(error) => {
                if unlinkat(dir, &temp, AtFlags::empty()).is_err() {
                    return Err(Residue);
                }
                Err(error)
            }
        }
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
    fn chain_is_intact(
        &self,
        root: &OwnedFd,
        chain: &[(OwnedFd, &str, (u64, u64))],
    ) -> Result<(), DirectoryReadError> {
        let named = statat(CWD, self.root.path(), AtFlags::SYMLINK_NOFOLLOW).map_err(|_| Escape)?;
        if stat_id(&named) != identity(root)? {
            return Err(Escape);
        }
        let mut above = root;
        for (handle, name, id) in chain {
            let entry = statat(above, *name, AtFlags::SYMLINK_NOFOLLOW).map_err(|_| Escape)?;
            if stat_id(&entry) != *id {
                return Err(Escape);
            }
            above = handle;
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

const LOCK_FILE: &str = ".archkeel.lock";

static TEMPORARIES: AtomicU64 = AtomicU64::new(0);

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
    use std::io::Write;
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
            ),
        );
        assert_eq!(moved, Err(Changed));
        assert_eq!(fs::read(root.join("node")).unwrap(), b"another writer");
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

    #[test]
    fn the_lock_is_exclusive_and_leaves_one_lock_file() {
        let root = scratch("contract-write-lock");
        let text = root.to_str().unwrap().to_owned();
        let order = std::sync::Mutex::new(Vec::new());
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let files = ContractDirectories::new(Root::of(&text).unwrap(), 1024).unwrap();
                files
                    .exclusive(|| {
                        order.lock().unwrap().push("first in");
                        std::thread::sleep(std::time::Duration::from_millis(300));
                        order.lock().unwrap().push("first out");
                    })
                    .unwrap();
            });
            std::thread::sleep(std::time::Duration::from_millis(100));
            scope.spawn(|| {
                let files = ContractDirectories::new(Root::of(&text).unwrap(), 1024).unwrap();
                files
                    .exclusive(|| order.lock().unwrap().push("second in"))
                    .unwrap();
            });
        });
        assert_eq!(
            *order.lock().unwrap(),
            ["first in", "first out", "second in"]
        );
        assert!(root.join(".archkeel.lock").is_file());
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
