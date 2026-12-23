// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Contained parallel file hashing for [`super::SourceInventory`].

use std::collections::{BTreeMap, HashMap};
#[cfg(not(unix))]
use std::fs;
use std::fs::File;
use std::io::Read;
#[cfg(unix)]
use std::os::fd::OwnedFd;
#[cfg(not(unix))]
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

#[cfg(unix)]
use rustix::fs::{openat, readlinkat, statat, AtFlags, FileType, Mode, OFlags, CWD};
#[cfg(unix)]
use rustix::io::Errno;

use archkeel_facts::identity::sha256_hex;

use crate::refusal::{refused, Refusal};
use crate::repository_root::Root;

const MAX_HASH_BYTES: u64 = 2 << 30;
const REUSED_BUF_BYTES: usize = 65_536;
const UNREADABLE_PERMISSION_DENIED: &str = "unreadable:permission-denied";

pub(super) fn hash_all_paths(
    root: &Root,
    paths: &[String],
) -> Result<HashMap<String, String>, Refusal> {
    #[cfg(unix)]
    return hash_all_paths_unix(root, paths);
    #[cfg(not(unix))]
    return hash_all_paths_fallback(root, paths);
}

/// Give each extra input below a linked directory a fixed state. The hash never reads through it.
///
/// Git lists no path below a link, but a producer can name one, for example a linked `.dart_tool`.
pub(super) fn below_links(root: &Root, paths: &[String]) -> BTreeMap<String, String> {
    let mut linked = BTreeMap::new();
    for path in paths {
        let Some((dirs, _)) = path.rsplit_once('/') else {
            continue;
        };
        let mut parent = String::new();
        for segment in dirs.split('/') {
            if !parent.is_empty() {
                parent.push('/');
            }
            parent.push_str(segment);
            match std::fs::symlink_metadata(root.path().join(&parent)) {
                Ok(meta) if meta.file_type().is_symlink() => {
                    linked.insert(path.clone(), format!("linked-parent:{parent}"));
                    break;
                }
                Ok(meta) if meta.is_dir() => {}
                // A missing parent gives `missing`, and another error stays with the hash.
                _ => break,
            }
        }
    }
    linked
}

#[cfg(unix)]
fn hash_all_paths_unix(root: &Root, paths: &[String]) -> Result<HashMap<String, String>, Refusal> {
    let dir_flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let root_fd = openat(CWD, root.path(), dir_flags, Mode::empty())
        .map_err(|why| refused("root", format!("cannot open repository root: {why}")))?;
    let mut by_dir: BTreeMap<&str, Vec<(&str, &str)>> = BTreeMap::new();
    for path in paths {
        let (parent, name) = path.rsplit_once('/').unwrap_or(("", path.as_str()));
        by_dir
            .entry(parent)
            .or_default()
            .push((path.as_str(), name));
    }
    let groups: Vec<(&str, Vec<(&str, &str)>)> = by_dir.into_iter().collect();
    let workers = std::thread::available_parallelism()
        .map_or(4, |n| n.get().clamp(1, 8))
        .min(groups.len().max(1));
    let chunks = partition_dir_groups(&groups, paths.len(), workers);
    let total_bytes = AtomicU64::new(0);
    let results: Vec<Result<Vec<(String, String)>, Refusal>> = std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(chunks.len());
        for chunk in chunks {
            let root_ref = &root_fd;
            let total_ref = &total_bytes;
            handles.push(
                scope.spawn(move || hash_group_chunk_unix(root_ref, dir_flags, chunk, total_ref)),
            );
        }
        handles
            .into_iter()
            .map(|h| {
                h.join()
                    .unwrap_or_else(|_| Err(refused("collector", "hashing worker panicked")))
            })
            .collect()
    });
    let mut map = HashMap::with_capacity(paths.len());
    for res in results {
        for (k, v) in res? {
            map.insert(k, v);
        }
    }
    Ok(map)
}

#[cfg(unix)]
type DirGroup<'a> = (&'a str, Vec<(&'a str, &'a str)>);

#[cfg(unix)]
fn partition_dir_groups<'a>(
    groups: &'a [DirGroup<'a>],
    total_files: usize,
    workers: usize,
) -> Vec<&'a [DirGroup<'a>]> {
    if groups.is_empty() || workers <= 1 {
        return vec![groups];
    }
    let target = total_files.div_ceil(workers).max(1);
    let mut out = Vec::with_capacity(workers);
    let mut start = 0;
    let mut count = 0;
    for (idx, (_, files)) in groups.iter().enumerate() {
        count += files.len();
        let remaining_groups = groups.len().saturating_sub(idx + 1);
        let remaining_slots = workers.saturating_sub(out.len() + 1);
        if remaining_slots > 0 && count >= target && remaining_groups >= remaining_slots {
            if let Some(slice) = groups.get(start..=idx) {
                out.push(slice);
            }
            start = idx + 1;
            count = 0;
        }
    }
    if let Some(tail) = groups.get(start..) {
        if !tail.is_empty() {
            out.push(tail);
        }
    }
    out
}

#[cfg(unix)]
struct DirStack<'a> {
    root_fd: &'a OwnedFd,
    dir_flags: OFlags,
    /// Active `(segment, opened_fd)` chain from `root_fd` — bounded to `O(path_depth)`.
    stack: Vec<(&'a str, Option<OwnedFd>)>,
}

#[cfg(unix)]
impl<'a> DirStack<'a> {
    fn new(root_fd: &'a OwnedFd, dir_flags: OFlags) -> Self {
        Self {
            root_fd,
            dir_flags,
            stack: Vec::new(),
        }
    }

    fn resolve(&mut self, dir: &'a str) -> Result<Option<&OwnedFd>, Refusal> {
        if dir.is_empty() {
            self.stack.clear();
            return Ok(Some(self.root_fd));
        }
        let segs: Vec<&str> = dir.split('/').collect();
        let common = self
            .stack
            .iter()
            .zip(&segs)
            .take_while(|((existing, _), next)| existing == *next)
            .count();
        self.stack.truncate(common);
        let mut built = String::new();
        for (idx, &segment) in segs.iter().enumerate() {
            if !built.is_empty() {
                built.push('/');
            }
            built.push_str(segment);
            if idx < common {
                continue;
            }
            let parent = match self.stack.last() {
                Some((_, Some(fd))) => Some(fd),
                Some((_, None)) => None,
                None => Some(self.root_fd),
            };
            let opened = open_dir_segment(parent, &built, segment, self.dir_flags)?;
            self.stack.push((segment, opened));
        }
        Ok(self.stack.last().and_then(|(_, opt)| opt.as_ref()))
    }
}

#[cfg(unix)]
fn hash_group_chunk_unix<'a>(
    root_fd: &'a OwnedFd,
    dir_flags: OFlags,
    chunk: &[DirGroup<'a>],
    total_bytes: &AtomicU64,
) -> Result<Vec<(String, String)>, Refusal> {
    let mut dirs = DirStack::new(root_fd, dir_flags);
    let mut buf = Vec::with_capacity(REUSED_BUF_BYTES);
    let mut out = Vec::new();
    for (parent, entries) in chunk {
        let Some(dir_fd) = dirs.resolve(parent)? else {
            for (path, _) in entries {
                out.push(((*path).to_owned(), "missing".to_owned()));
            }
            continue;
        };
        for (path, name) in entries {
            let value = hash_entry_unix(dir_fd, path, name, total_bytes, &mut buf)?;
            out.push(((*path).to_owned(), value));
        }
    }
    Ok(out)
}

#[cfg(unix)]
fn open_dir_segment(
    cursor: Option<&OwnedFd>,
    built: &str,
    segment: &str,
    dir_flags: OFlags,
) -> Result<Option<OwnedFd>, Refusal> {
    let Some(parent_fd) = cursor else {
        return Ok(None);
    };
    match openat(parent_fd, segment, dir_flags, Mode::empty()) {
        Ok(fd) => Ok(Some(fd)),
        Err(Errno::NOENT) => Ok(None),
        Err(Errno::LOOP) => Err(refused(
            "collector",
            format!("snapshot path has a linked parent: {built}"),
        )),
        Err(Errno::NOTDIR) => match statat(parent_fd, segment, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(st) if FileType::from_raw_mode(st.st_mode) == FileType::Symlink => Err(refused(
                "collector",
                format!("snapshot path has a linked parent: {built}"),
            )),
            Ok(_) | Err(Errno::NOENT) => Ok(None),
            Err(why) => Err(refused(
                "collector",
                format!("cannot stat parent directory {built}: {why}"),
            )),
        },
        Err(why) => Err(refused(
            "collector",
            format!("cannot open directory {built}: {why}"),
        )),
    }
}

#[cfg(unix)]
fn hash_entry_unix(
    dir_fd: &OwnedFd,
    full_path: &str,
    name: &str,
    total_bytes: &AtomicU64,
    buf: &mut Vec<u8>,
) -> Result<String, Refusal> {
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK;
    match openat(dir_fd, name, flags, Mode::empty()) {
        Ok(fd) => {
            let file = File::from(fd);
            let meta = file
                .metadata()
                .map_err(|why| refused("collector", format!("cannot stat {full_path}: {why}")))?;
            if meta.is_dir() {
                return Ok("directory".to_owned());
            }
            if !meta.is_file() {
                return Err(refused(
                    "collector",
                    format!("snapshot contains unsupported file: {full_path}"),
                ));
            }
            hash_regular_file(file, full_path, total_bytes, buf)
        }
        Err(Errno::NOENT) => Ok("missing".to_owned()),
        // Record permission denial as a fixed state so an unrelated unreadable file does not
        // block readable scopes; producers that need the bytes still report their own gap (#2972).
        Err(Errno::ACCESS | Errno::PERM) => Ok(UNREADABLE_PERMISSION_DENIED.to_owned()),
        Err(Errno::ISDIR) => Ok("directory".to_owned()),
        Err(Errno::LOOP) => {
            let st = statat(dir_fd, name, AtFlags::SYMLINK_NOFOLLOW)
                .map_err(|why| refused("collector", format!("cannot stat {full_path}: {why}")))?;
            if FileType::from_raw_mode(st.st_mode) == FileType::Symlink {
                let target = readlinkat(dir_fd, name, Vec::new()).map_err(|why| {
                    refused("collector", format!("cannot read link {full_path}: {why}"))
                })?;
                Ok(encode_link_target(target.as_bytes()))
            } else {
                Err(refused(
                    "collector",
                    format!("snapshot path has a linked entry: {full_path}"),
                ))
            }
        }
        Err(why) => Err(refused(
            "collector",
            format!("cannot read {full_path}: {why}"),
        )),
    }
}

#[cfg(not(unix))]
fn hash_all_paths_fallback(
    root: &Root,
    paths: &[String],
) -> Result<HashMap<String, String>, Refusal> {
    let mut verified_dirs: HashMap<String, bool> = HashMap::new();
    verified_dirs.insert(String::new(), true);
    let total_bytes = AtomicU64::new(0);
    let mut buf = Vec::with_capacity(REUSED_BUF_BYTES);
    let mut map = HashMap::with_capacity(paths.len());
    for path in paths {
        let (parent, _) = path.rsplit_once('/').unwrap_or(("", path));
        if !verify_parent_fallback(root.path(), parent, &mut verified_dirs)? {
            map.insert(path.clone(), "missing".to_owned());
            continue;
        }
        let target = root.path().join(path);
        let meta = match fs::symlink_metadata(&target) {
            Ok(meta) => meta,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                map.insert(path.clone(), "missing".to_owned());
                continue;
            }
            Err(err) => {
                return Err(refused("collector", format!("cannot stat {path}: {err}")));
            }
        };
        let value = if meta.file_type().is_symlink() {
            let link = fs::read_link(&target)
                .map_err(|err| refused("collector", format!("cannot read link {path}: {err}")))?;
            encode_link_target(link.as_os_str().as_encoded_bytes())
        } else if meta.is_dir() {
            "directory".to_owned()
        } else if meta.is_file() {
            match File::open(&target) {
                Ok(file) => hash_regular_file(file, path, &total_bytes, &mut buf)?,
                Err(err) if err.kind() == std::io::ErrorKind::PermissionDenied => {
                    UNREADABLE_PERMISSION_DENIED.to_owned()
                }
                Err(err) => {
                    return Err(refused("collector", format!("cannot open {path}: {err}")));
                }
            }
        } else {
            return Err(refused(
                "collector",
                format!("snapshot contains unsupported file: {path}"),
            ));
        };
        map.insert(path.clone(), value);
    }
    Ok(map)
}

#[cfg(not(unix))]
fn verify_parent_fallback(
    root: &Path,
    parent: &str,
    cache: &mut HashMap<String, bool>,
) -> Result<bool, Refusal> {
    if let Some(&exists) = cache.get(parent) {
        return Ok(exists);
    }
    let mut built = String::new();
    let mut exists = true;
    for seg in parent.split('/') {
        if !built.is_empty() {
            built.push('/');
        }
        built.push_str(seg);
        if let Some(&cached) = cache.get(&built) {
            exists = cached;
            continue;
        }
        if !exists {
            cache.insert(built.clone(), false);
            continue;
        }
        match fs::symlink_metadata(root.join(&built)) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(refused(
                    "collector",
                    format!("snapshot path has a linked parent: {built}"),
                ));
            }
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => {
                exists = false;
            }
            Err(err)
                if matches!(
                    err.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
                ) =>
            {
                exists = false;
            }
            Err(err) => {
                return Err(refused(
                    "collector",
                    format!("cannot stat parent directory {built}: {err}"),
                ));
            }
        }
        cache.insert(built.clone(), exists);
    }
    Ok(exists)
}

fn encode_link_target(bytes: &[u8]) -> String {
    if let Ok(text) = std::str::from_utf8(bytes) {
        return format!("link:{text}");
    }
    use std::fmt::Write;
    let mut out = String::with_capacity("link-hex:".len() + bytes.len().saturating_mul(2));
    out.push_str("link-hex:");
    for &byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn charge_bytes(total_bytes: &AtomicU64, n: u64, max_bytes: u64) -> Result<(), Refusal> {
    total_bytes
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |prev| {
            let next = prev.checked_add(n)?;
            (next <= max_bytes).then_some(next)
        })
        .map(|_| ())
        .map_err(|_| {
            refused(
                "collector",
                "the snapshot exceeds the 2 GiB fingerprint limit",
            )
        })
}

fn hash_regular_file(
    file: File,
    path: &str,
    total_bytes: &AtomicU64,
    buf: &mut Vec<u8>,
) -> Result<String, Refusal> {
    hash_regular_file_within(file, path, total_bytes, MAX_HASH_BYTES, buf)
}

fn hash_regular_file_within(
    mut file: File,
    path: &str,
    total_bytes: &AtomicU64,
    max_bytes: u64,
    buf: &mut Vec<u8>,
) -> Result<String, Refusal> {
    buf.clear();
    let mut chunk = [0u8; REUSED_BUF_BYTES];
    loop {
        let n = file
            .read(&mut chunk)
            .map_err(|why| refused("collector", format!("cannot read {path}: {why}")))?;
        if n == 0 {
            break;
        }
        charge_bytes(total_bytes, n as u64, max_bytes)?;
        buf.extend_from_slice(chunk.get(..n).unwrap_or_default());
    }
    Ok(sha256_hex(buf))
}

#[cfg(test)]
#[path = "../tests/unit/source_inventory_hash_tests.rs"]
mod tests;
