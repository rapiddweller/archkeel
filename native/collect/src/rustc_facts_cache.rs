// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bound compiler-facts work and carry Cargo dependency outputs across driver versions.

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

const WORK_CACHE_LIMIT: usize = 3;

fn previous(work: &Path) -> Vec<PathBuf> {
    let Some(parent) = work.parent() else {
        return Vec::new();
    };
    let entries = match std::fs::read_dir(parent) {
        Ok(entries) => entries,
        Err(error) => {
            eprintln!("rustc facts: cannot read work cache: {error}");
            return Vec::new();
        }
    };
    let mut others: Vec<_> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .filter(|path| path != work)
        .collect();
    others.sort_by_key(|path| {
        std::fs::metadata(path.join("last-used"))
            .and_then(|metadata| metadata.modified())
            .ok()
    });
    others
}

pub(super) fn prune_work(work: &Path) {
    if let Err(error) = std::fs::create_dir_all(work) {
        eprintln!("rustc facts: cannot prepare work cache: {error}");
        return;
    }
    if let Err(error) = std::fs::File::create(work.join("last-used")) {
        eprintln!("rustc facts: cannot update work cache marker: {error}");
    }
    let others = previous(work);
    let remove = others.len().saturating_sub(WORK_CACHE_LIMIT - 1);
    for path in others.into_iter().take(remove) {
        if let Err(error) = std::fs::remove_dir_all(&path) {
            eprintln!("rustc facts: cannot remove {}: {error}", path.display());
        }
    }
}

pub(super) fn donors(work: &Path, channel: &str, scope: &str, identity: &str) -> Vec<PathBuf> {
    let prefix = format!("{channel}-");
    let suffix = format!("-{scope}");
    previous(work)
        .into_iter()
        .rev()
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(&prefix) && name.ends_with(&suffix))
                && std::fs::read_to_string(path.join("identity.sha256"))
                    .is_ok_and(|found| found == identity)
        })
        .collect()
}

pub(super) fn reuse_target(
    old_target: &Path,
    target: &Path,
    clean: &mut Command,
) -> io::Result<()> {
    if target.try_exists()? {
        return Ok(());
    }
    // A previous driver can recur. Force Cargo to regenerate its workspace receipts.
    if clean
        .arg("--target-dir")
        .arg(old_target)
        .output()?
        .status
        .success()
    {
        std::fs::rename(old_target, target)?;
    }
    Ok(())
}
