// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bounded contract reads relative to open directory handles on Unix.

use std::cell::Cell;
use std::fs::File;
use std::io::Read;
use std::os::fd::OwnedFd;
use std::path::Component;

use rustix::fs::{open, openat, statat, AtFlags, Dir, FileType, Mode, OFlags};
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
                let name = name.to_str().map_err(|_| Unreadable)?;
                children.push(if path.is_empty() {
                    name.to_owned()
                } else {
                    format!("{path}/{name}")
                });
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
}
