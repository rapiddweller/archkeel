// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bound compiler-facts work and carry Cargo dependency outputs across driver versions.

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::facts_lock;
use crate::rustc_facts_command::sealed;
use crate::rustc_facts_job::Job;
use archkeel_facts::type_reach::{Field, Unavailable};

const WORK_CACHE_LIMIT: usize = 3;
// Older cores prune `work` without taking a key lock.
pub(super) const WORK_DIR: &str = "work-v2";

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

pub(super) fn lock_path(work: &Path) -> PathBuf {
    // Work can be deleted while the lock still names the key.
    work.with_added_extension("lock")
}

pub(super) fn prepare_work(work: &Path, identity: &str) -> io::Result<()> {
    let marker = work.join("identity.sha256");
    if std::fs::read_to_string(&marker).ok().as_deref() != Some(identity) {
        if work.try_exists()? {
            std::fs::remove_dir_all(work)?;
        }
        std::fs::create_dir_all(work)?;
        std::fs::write(marker, identity)?;
    }
    if let Err(error) = std::fs::File::create(work.join("last-used")) {
        eprintln!("rustc facts: cannot update work cache marker: {error}");
    }
    Ok(())
}

pub(super) fn prune_work(work: &Path) {
    let others = previous(work);
    let mut remaining = others.len().saturating_sub(WORK_CACHE_LIMIT - 1);
    for path in others {
        if remaining == 0 {
            break;
        }
        match remove_idle(&path) {
            Ok(removed) => remaining -= usize::from(removed),
            Err(error) => eprintln!("rustc facts: cannot remove {}: {error}", path.display()),
        }
    }
}

fn remove_idle(work: &Path) -> io::Result<bool> {
    let Some(_guard) = facts_lock::try_acquire(&lock_path(work))? else {
        return Ok(false);
    };
    if work.try_exists()? {
        std::fs::remove_dir_all(work)?;
    }
    Ok(true)
}

pub(super) fn donors(work: &Path, channel: &str, scope: &str) -> Vec<PathBuf> {
    let prefix = format!("{channel}-");
    let suffix = format!("-{scope}");
    previous(work)
        .into_iter()
        .rev()
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(&prefix) && name.ends_with(&suffix))
        })
        .collect()
}

fn reuse_target(job: &Job<'_>, donor: &Path, target: &Path) -> io::Result<bool> {
    if target.try_exists()? {
        return Ok(true);
    }
    let Some(_guard) = facts_lock::try_acquire(&lock_path(donor))? else {
        return Ok(false);
    };
    let old_target = donor.join("target");
    if std::fs::read_to_string(donor.join("identity.sha256"))
        .ok()
        .as_deref()
        != Some(job.identity)
        || !old_target.is_dir()
    {
        return Ok(false);
    }
    // A previous driver can recur. Force Cargo to regenerate its workspace receipts.
    if sealed(job.rustup, job.channel, "clean")
        .args(["--workspace", "--locked", "--manifest-path"])
        .arg(job.manifest)
        .current_dir(job.manifest.parent().unwrap_or(job.manifest))
        .arg("--target-dir")
        .arg(&old_target)
        .output()?
        .status
        .success()
    {
        std::fs::rename(old_target, target)?;
        return Ok(true);
    }
    Ok(false)
}

/// Reuse the first matching donor's shared Cargo `target` directory into `work/target`.
pub(super) fn reuse_shared_target(job: &Job<'_>) -> io::Result<()> {
    let target = job.work.join("target");
    for donor in &job.donors {
        if reuse_target(job, donor, &target)? {
            break;
        }
    }
    Ok(())
}

/// Clean only workspace member artifacts in `target` for the requested profile, keeping compiled
/// external dependencies warm across configurations.
pub(super) fn clean_workspace(target: &Path, mut clean: Command) -> io::Result<bool> {
    if !target.is_dir() {
        return Ok(true);
    }
    Ok(clean
        .arg("--target-dir")
        .arg(target)
        .output()?
        .status
        .success())
}

pub(super) fn receipt_dir(cache: &Path) -> io::Result<PathBuf> {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let parent = cache.join("descriptors");
    std::fs::create_dir_all(&parent)?;
    loop {
        let unique = COUNT.fetch_add(1, Ordering::Relaxed);
        let dir = parent.join(format!("{}-{unique}", std::process::id()));
        match std::fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => (),
            Err(error) => return Err(error),
        }
    }
}

pub(super) fn copy_units(
    raw: &Path,
    published: &Path,
    units: &[String],
) -> Result<(), Unavailable> {
    std::fs::create_dir_all(published).map_err(Unavailable::Cache)?;
    for unit in units {
        let file = format!("{unit}.jsonl");
        std::fs::copy(raw.join(&file), published.join(file))
            .map_err(|_| Unavailable::BindingMismatch(Field::Unit(unit.clone())))?;
    }
    Ok(())
}
