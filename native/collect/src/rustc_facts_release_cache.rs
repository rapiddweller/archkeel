// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Validate the persistent production receipts before Cargo can reuse them.

use archkeel_facts::identity::sha256_hex;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::rustc_facts_job::Job;
use crate::rustc_facts_records::{
    check_header, load, source_digests, sources_match, ReceiptIdentity,
};
use archkeel_facts::type_reach::{CompilerReceipts, Config};

pub(super) fn publish(
    raw: &Path,
    published: &Path,
    units: &[String],
    sealed: Option<&BTreeMap<String, String>>,
) -> Option<()> {
    std::fs::create_dir_all(published).ok()?;
    for unit in units {
        let name = format!("{unit}.jsonl");
        let bytes = std::fs::read(raw.join(&name)).ok()?;
        if sealed.is_some_and(|hashes| hashes.get(&name) != Some(&sha256_hex(&bytes))) {
            return None;
        }
        std::fs::write(published.join(name), bytes).ok()?;
    }
    Some(())
}

pub(super) struct CheckedRelease {
    release: (Config, BTreeMap<String, String>),
    stamps: Vec<(PathBuf, u64, SystemTime)>,
}

pub(super) fn recheck_published(
    receipts: &mut CompilerReceipts,
    root: &Path,
) -> Vec<CheckedRelease> {
    let mut verified = Vec::new();
    for entry in &mut receipts.release.runs {
        let was_complete = entry.complete;
        let index = std::fs::read(entry.run.dir.with_extension("index"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Index>(&bytes).ok());
        let mut stamps = Vec::new();
        let units: Option<BTreeMap<_, _>> = if entry.complete
            && !entry.run.units.is_empty()
            && index
                .as_ref()
                .is_some_and(|index| index.receipts.len() == entry.run.units.len())
        {
            entry
                .run
                .units
                .iter()
                .map(|unit| {
                    let (text, stamp) = checked_unit(&entry.run.dir, unit, index.as_ref()?, root)?;
                    stamps.push(stamp);
                    Some((unit.clone(), text))
                })
                .collect()
        } else {
            None
        };
        entry.complete &= units.is_some();
        if let Some(units) = units {
            verified.push(CheckedRelease {
                release: (entry.run.config.clone(), units),
                stamps,
            });
        }
        if was_complete && !entry.complete {
            eprintln!(
                "rustc facts: {} published receipts or inputs changed or are unreadable",
                entry.run.config.cfg_name()
            );
        }
    }
    verified
}

fn checked_unit(
    dir: &Path,
    unit: &str,
    index: &Index,
    root: &Path,
) -> Option<(String, (PathBuf, u64, SystemTime))> {
    let name = format!("{unit}.jsonl");
    let path = dir.join(&name);
    let before = std::fs::metadata(&path).ok()?;
    let stamp = (before.len(), before.modified().ok()?);
    let bytes = std::fs::read(&path).ok()?;
    let after = std::fs::metadata(&path).ok()?;
    if stamp != (after.len(), after.modified().ok()?)
        || index.receipts.get(&name) != Some(&sha256_hex(&bytes))
    {
        return None;
    }
    let text = String::from_utf8(bytes).ok()?;
    let (header, _, decoded) = load(&text)?;
    (decoded && sources_match(&header, root)).then_some((text, (path, stamp.0, stamp.1)))
}

pub(super) fn accept_published(
    receipts: &mut CompilerReceipts,
    checked: Vec<CheckedRelease>,
) -> Vec<(Config, BTreeMap<String, String>)> {
    checked
        .into_iter()
        .filter_map(|item| {
            let unchanged = item.stamps.iter().all(|(path, length, modified)| {
                std::fs::metadata(path).ok().is_some_and(|metadata| {
                    metadata.len() == *length && metadata.modified().ok().as_ref() == Some(modified)
                })
            });
            if !unchanged {
                if let Some(entry) = receipts
                    .release
                    .runs
                    .iter_mut()
                    .find(|entry| entry.run.config == item.release.0)
                {
                    entry.complete = false;
                }
                eprintln!("rustc facts: published receipt changed after validation");
                return None;
            }
            Some(item.release)
        })
        .collect()
}

#[derive(PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Index {
    profile: Profile,
    keep_written: bool,
    receipts: BTreeMap<String, String>,
}

#[derive(PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum Profile {
    Release,
}

fn valid_file(path: &Path, job: &Job<'_>, config: &str) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    let text = std::str::from_utf8(&bytes).ok()?;
    let (header, _, decoded) = load(text)?;
    if !decoded || header["exclude_test_registrations"] != false {
        return None;
    }
    let source_digests = source_digests(&header, Path::new(job.root))?;
    let inputs = source_digests
        .iter()
        .map(|(path, digest)| (path.as_str(), digest.as_str()))
        .collect();
    check_header(
        &header,
        (path.file_stem()?.to_str()?, config),
        ReceiptIdentity {
            rustc: job.rustc,
            target: job.target_triple,
            driver: job.driver_sha256,
            lock: job.lock_sha256,
        },
        &inputs,
    )?;
    Some(sha256_hex(&bytes))
}

pub(super) fn receipt_hashes(
    raw: &Path,
    job: &Job<'_>,
    config: &str,
) -> Option<BTreeMap<String, String>> {
    let mut hashes = BTreeMap::new();
    for entry in std::fs::read_dir(raw).ok()? {
        let entry = entry.ok()?;
        let path = entry.path();
        if path.extension()?.to_str()? != "jsonl" {
            return None;
        }
        hashes.insert(
            entry.file_name().into_string().ok()?,
            valid_file(&path, job, config)?,
        );
    }
    (!hashes.is_empty()).then_some(hashes)
}

pub(super) fn valid(raw: &Path, job: &Job<'_>, config: &str, keep_written: bool) -> bool {
    let index = raw.with_extension("index");
    let Some(hashes) = receipt_hashes(raw, job, config) else {
        return false;
    };
    let Ok(bytes) = std::fs::read(index) else {
        return false;
    };
    let Ok(index) = serde_json::from_slice::<Index>(&bytes) else {
        return false;
    };
    index
        == (Index {
            profile: Profile::Release,
            keep_written,
            receipts: hashes,
        })
}

pub(super) fn seal(
    raw: &Path,
    job: &Job<'_>,
    config: &str,
    keep_written: bool,
    expected: &BTreeMap<String, String>,
) -> Option<()> {
    let hashes = receipt_hashes(raw, job, config)?;
    if &hashes != expected {
        return None;
    }
    let data = serde_json::to_vec(&Index {
        profile: Profile::Release,
        keep_written,
        receipts: hashes.clone(),
    })
    .ok()?;
    if std::fs::write(raw.with_extension("index"), data).is_err() {
        let _ = std::fs::remove_file(raw.with_extension("index"));
        return None;
    }
    Some(())
}
