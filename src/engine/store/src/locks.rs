// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bounded SQLite file locks (`.builder`, `.publisher`, `.lease-<slot>`) and cache eviction.

use std::collections::btree_map::Entry;
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use archkeel_facts::identity::sha256_hex;
use rusqlite::{Connection, ErrorCode, OpenFlags};

use crate::error::StoreError;
use crate::schema::{BUILDING_PREFIX, LEASE_LOCK_PREFIX};

pub(crate) const EXCL_TIMEOUT_MS: u64 = 30_000;
pub(crate) const READER_TIMEOUT_MS: u64 = 5_000;

/// Active SQLite byte-range lock guard; closing the connection releases the lock.
pub(crate) struct SqlLock(
    #[expect(dead_code, reason = "keeps SQLite byte-range lock open until dropped")] Connection,
);

impl SqlLock {
    /// Acquire a shared (`exclusive = false`) or exclusive lock matching Python `store.py:_lock`.
    pub(crate) fn acquire(
        path: &Path,
        exclusive: bool,
        timeout_ms: u64,
    ) -> Result<Self, StoreError> {
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE;
        let conn = Connection::open_with_flags(path, flags).map_err(|e| map_lock_err(path, e))?;
        conn.busy_timeout(Duration::from_millis(timeout_ms))
            .map_err(|e| map_lock_err(path, e))?;
        conn.pragma_update(None, "journal_mode", "MEMORY")
            .map_err(|e| map_lock_err(path, e))?;
        conn.execute_batch(if exclusive {
            "BEGIN EXCLUSIVE"
        } else {
            "BEGIN"
        })
        .map_err(|e| map_lock_err(path, e))?;
        conn.query_row("SELECT count(*) FROM sqlite_schema", [], |_| Ok(()))
            .map_err(|e| map_lock_err(path, e))?;
        Ok(Self(conn))
    }
}

fn map_lock_err(path: &Path, err: rusqlite::Error) -> StoreError {
    match &err {
        rusqlite::Error::SqliteFailure(f, _) if f.code == ErrorCode::DatabaseBusy => {
            StoreError::Busy(format!("lock busy: {}", path.display()))
        }
        _ => StoreError::Sqlite(err),
    }
}

pub(crate) fn is_hex(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Verify that `repo_hash` is 64 lowercase hex chars and `final_path` lives under `cache_root/<repo_hash>`.
pub(crate) fn validate_store_plan_dir(
    cache_root: &Path,
    repo_hash: &str,
    final_path: &Path,
) -> Result<(), StoreError> {
    if !is_hex(repo_hash, 64) {
        return Err(StoreError::InvalidInput(format!(
            "invalid repo_hash (expected 64 lowercase hex chars): {repo_hash}"
        )));
    }
    let expected_parent = cache_root.join(repo_hash);
    if final_path.parent() != Some(expected_parent.as_path()) || final_path.file_name().is_none() {
        return Err(StoreError::InvalidInput(format!(
            "final_path {} must sit directly under {}",
            final_path.display(),
            expected_parent.display()
        )));
    }
    Ok(())
}

/// Resolve the cache root above `<repo-hash>/<store>.sqlite3`, matching `store.py:_root`.
pub(crate) fn cache_root_of(path: &Path) -> PathBuf {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let in_repo = parent
        .file_name()
        .and_then(OsStr::to_str)
        .is_some_and(|n| is_hex(n, 64));
    if in_repo {
        parent.parent().unwrap_or(parent).to_path_buf()
    } else {
        parent.to_path_buf()
    }
}

/// Hash the physical cache path so aliases share the Python reader’s lease slot.
pub fn lease_path(path: &Path) -> Result<PathBuf, StoreError> {
    let absolute = std::path::absolute(path)?;
    // The repository directory and snapshot may not exist when the slot is selected.
    let root = cache_root_of(&absolute);
    let relative = absolute
        .strip_prefix(&root)
        .map_err(|error| StoreError::InvalidInput(error.to_string()))?;
    let abs = dunce::canonicalize(&root)?.join(relative);
    #[cfg(unix)]
    let bytes = std::os::unix::ffi::OsStrExt::as_bytes(abs.as_os_str());
    #[cfg(not(unix))]
    let owned = abs.to_string_lossy().into_owned().into_bytes();
    #[cfg(not(unix))]
    let bytes = owned.as_slice();
    let digest = sha256_hex(bytes);
    let slot = digest
        .get(..2)
        .ok_or_else(|| StoreError::InvalidInput("empty digest".to_owned()))?;
    Ok(cache_root_of(&abs).join(format!("{LEASE_LOCK_PREFIX}{slot}")))
}

fn is_managed_store(path: &Path) -> bool {
    let (Some(stem), Some("sqlite3")) = (
        path.file_stem().and_then(OsStr::to_str),
        path.extension().and_then(OsStr::to_str),
    ) else {
        return false;
    };
    if !path
        .parent()
        .and_then(Path::file_name)
        .and_then(OsStr::to_str)
        .is_some_and(|n| is_hex(n, 64))
    {
        return false;
    }
    is_hex(stem, 64)
        || stem
            .split_once("--code-")
            .is_some_and(|(ev, c)| is_hex(ev, 64) && is_hex(c, 64))
        || stem
            .split_once('-')
            .is_some_and(|(a, b)| is_hex(a, 64) && is_hex(b, 32))
}

/// Sum sizes of published files under `cache_root`, ignoring `.building-*` and `.building.sqlite3`.
pub(crate) fn cache_usage(cache_root: &Path) -> Result<u64, StoreError> {
    let entries = match fs::read_dir(cache_root) {
        Ok(entries) => entries,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(0),
        Err(err) => return Err(err.into()),
    };
    let mut total: u64 = 0;
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with(BUILDING_PREFIX) || name_str == ".building.sqlite3" {
            continue;
        }
        let meta = match entry.metadata() {
            Ok(meta) => meta,
            Err(err) if err.kind() == ErrorKind::NotFound => continue,
            Err(err) => return Err(err.into()),
        };
        total = total.saturating_add(if meta.is_dir() {
            cache_usage(&entry.path())?
        } else {
            meta.len()
        });
    }
    Ok(total)
}

/// Evict oldest unleased managed stores under `cache_root` until `needed` bytes are reclaimed.
pub(crate) fn evict(cache_root: &Path, keep: &Path, needed: u64) -> Result<u64, StoreError> {
    if needed == 0 {
        return Ok(0);
    }
    let candidates = collect_eviction_candidates(cache_root, keep)?;
    let mut held_locks: BTreeMap<PathBuf, SqlLock> = BTreeMap::new();
    let mut selected: Vec<(u64, PathBuf)> = Vec::new();
    let mut reclaimable: u64 = 0;

    for (_, size, path) in candidates {
        let lp = lease_path(&path)?;
        if let Entry::Vacant(entry) = held_locks.entry(lp) {
            match SqlLock::acquire(entry.key(), true, 0) {
                Ok(guard) => {
                    entry.insert(guard);
                }
                Err(StoreError::Busy(_)) => continue,
                Err(err) => return Err(err),
            }
        }
        selected.push((size, path));
        reclaimable = reclaimable.saturating_add(size);
        if reclaimable >= needed {
            break;
        }
    }

    // Never unlink any store if total reclaimable bytes cannot satisfy `needed`.
    if reclaimable < needed {
        return Ok(0);
    }

    let mut reclaimed: u64 = 0;
    for (size, path) in selected {
        if fs::remove_file(&path).is_ok() {
            reclaimed = reclaimed.saturating_add(size);
        }
    }
    Ok(reclaimed)
}

fn collect_eviction_candidates(
    cache_root: &Path,
    keep: &Path,
) -> Result<Vec<(u128, u64, PathBuf)>, StoreError> {
    let mut candidates: Vec<(u128, u64, PathBuf)> = Vec::new();
    for entry in fs::read_dir(cache_root)? {
        let entry = entry?;
        if !entry.file_type().is_ok_and(|ft| ft.is_dir()) {
            continue;
        }
        let sub = match fs::read_dir(entry.path()) {
            Ok(sub) => sub,
            Err(err) if err.kind() == ErrorKind::NotFound => continue,
            Err(err) => return Err(err.into()),
        };
        for item in sub.flatten() {
            let path = item.path();
            if path == keep || !is_managed_store(&path) {
                continue;
            }
            let Ok(meta) = item.metadata() else {
                continue;
            };
            let mtime = meta
                .modified()
                .unwrap_or(SystemTime::UNIX_EPOCH)
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos());
            candidates.push((mtime, meta.len(), path));
        }
    }
    candidates.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.2.cmp(&b.2)));
    Ok(candidates)
}
