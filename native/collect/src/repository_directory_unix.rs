// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bounded contract reads relative to open directory handles on Unix.

use std::cell::Cell;
use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::OwnedFd;
use std::path::Component;

use rustix::fs::{
    mkdirat, open, openat, renameat, statat, unlinkat, AtFlags, Dir, FileType, Mode, OFlags,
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
}

use DirectoryReadError::{Escape, TooMany, Unreadable};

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

    /// Replace or create a regular file below the root. Each parent directory is opened, or created, through
    /// the handle of the one before it, so no link is followed. The bytes go to a new temporary file in the
    /// same directory, are flushed, and are renamed over the target: a reader sees the old file or the new
    /// one. Several files are not one transaction.
    pub fn write(&self, path: &str, bytes: &[u8]) -> Result<(), DirectoryReadError> {
        if path.is_empty() || !relative(path) {
            return Err(Escape);
        }
        let (parent, name) = path.rsplit_once('/').unwrap_or(("", path));
        let mut dir =
            openat(&self.handle, ".", DIR_FLAGS, Mode::empty()).map_err(directory_error)?;
        for part in parent.split('/').filter(|part| !part.is_empty()) {
            dir = match openat(&dir, part, DIR_FLAGS, Mode::empty()) {
                Ok(handle) => handle,
                Err(Errno::NOENT) => {
                    mkdirat(&dir, part, Mode::from_bits_truncate(0o755)).map_err(|_| Unreadable)?;
                    openat(&dir, part, DIR_FLAGS, Mode::empty()).map_err(directory_error)?
                }
                Err(error) => return Err(directory_error(error)),
            };
        }
        let temp = format!(".{name}.tmp-{}", std::process::id());
        let flags =
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let handle =
            openat(&dir, &temp, flags, Mode::from_bits_truncate(0o644)).map_err(|_| Unreadable)?;
        let mut file = File::from(handle);
        let written = file.write_all(bytes).and_then(|()| file.sync_all());
        let renamed = written
            .map_err(|_| Unreadable)
            .and_then(|()| renameat(&dir, &temp, &dir, name).map_err(|_| Unreadable));
        if renamed.is_err() {
            let _ = unlinkat(&dir, &temp, AtFlags::empty());
        }
        renamed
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
    fn an_open_child_can_move_outside_the_repository_before_a_write() {
        let holder = scratch("contract-write-move");
        let root = holder.join("repo");
        let outside = holder.join("outside");
        fs::create_dir(&root).unwrap();
        fs::create_dir(&outside).unwrap();
        fs::create_dir(root.join("child")).unwrap();
        let files =
            ContractDirectories::new(Root::of(root.to_str().unwrap()).unwrap(), 1024).unwrap();
        let child = files.directory("child").unwrap();
        fs::rename(root.join("child"), outside.join("child")).unwrap();
        let fd = openat(
            &child,
            "node",
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL,
            Mode::RUSR | Mode::WUSR,
        )
        .unwrap();
        File::from(fd).write_all(b"outside").unwrap();
        assert_eq!(fs::read(outside.join("child/node")).unwrap(), b"outside");
        assert_eq!(files.read("child/node"), Err(Unreadable));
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
