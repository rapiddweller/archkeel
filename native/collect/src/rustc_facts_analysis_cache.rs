// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Validate the persistent compiler analysis receipts before Cargo can reuse them.

use archkeel_facts::identity::sha256_hex;
use archkeel_facts::indirect_calls::inventory_written;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::rustc_facts_job::Job;
use crate::rustc_facts_records::{
    check_header, load, source_digests, sources_match, ReceiptIdentity,
};
use archkeel_facts::type_reach::{CompilerReceipts, Config};

/// Cache SHA-256 digests of repository source files within one synchronous verification pass.
#[derive(Default)]
pub(super) struct SourceDigestCache {
    digests: BTreeMap<String, String>,
}

impl SourceDigestCache {
    fn ensure(&mut self, build: &Value, root: &Path) -> Option<Vec<(String, String)>> {
        let files = build.get("files")?.as_array()?;
        if files.is_empty() {
            return None;
        }
        let mut entries = Vec::with_capacity(files.len());
        let mut missing = Vec::new();
        for file in files {
            let [path, digest] = file.as_array()?.as_slice() else {
                return None;
            };
            let (path, digest) = (path.as_str()?, digest.as_str()?);
            if !self.digests.contains_key(path) {
                missing.push(serde_json::json!([path, digest]));
            }
            entries.push((path.to_owned(), digest.to_owned()));
        }
        if !missing.is_empty() {
            let subset = serde_json::json!({ "files": missing });
            let loaded = source_digests(&subset, root)?;
            self.digests.extend(loaded);
        }
        Some(entries)
    }

    pub(super) fn source_digests(
        &mut self,
        build: &Value,
        root: &Path,
    ) -> Option<BTreeMap<String, String>> {
        let entries = self.ensure(build, root)?;
        entries
            .into_iter()
            .map(|(path, _)| {
                let digest = self.digests.get(&path)?.clone();
                Some((path, digest))
            })
            .collect()
    }

    pub(super) fn sources_match(&mut self, build: &Value, root: &Path) -> bool {
        let Some(entries) = self.ensure(build, root) else {
            return false;
        };
        entries.iter().all(|(path, expected)| {
            self.digests
                .get(path)
                .is_some_and(|actual| actual == expected)
        })
    }
}

pub(super) fn publish(raw: &Path, published: &Path, units: &[String]) -> Option<()> {
    std::fs::create_dir_all(published).ok()?;
    for unit in units {
        let name = format!("{unit}.jsonl");
        let bytes = std::fs::read(raw.join(&name)).ok()?;
        std::fs::write(published.join(name), bytes).ok()?;
    }
    Some(())
}

/// Publish already-validated receipt bytes without re-reading or re-hashing `raw`.
pub(super) fn publish_verified(
    published: &Path,
    units: &[String],
    files: &BTreeMap<String, Vec<u8>>,
) -> Option<()> {
    std::fs::create_dir_all(published).ok()?;
    for unit in units {
        let name = format!("{unit}.jsonl");
        let bytes = files.get(&name)?;
        std::fs::write(published.join(name), bytes).ok()?;
    }
    Some(())
}

pub(super) struct CheckedAnalysis {
    analysis: (Config, BTreeMap<String, String>),
    stamps: Vec<(PathBuf, u64, SystemTime)>,
}

pub(super) fn recheck_published(
    receipts: &mut CompilerReceipts,
    root: &Path,
) -> Vec<CheckedAnalysis> {
    let mut verified = Vec::new();
    let mut source_cache = SourceDigestCache::default();
    for entry in &mut receipts.analysis.runs {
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
                    let (text, stamp) = checked_unit(
                        &entry.run.dir,
                        unit,
                        index.as_ref()?,
                        root,
                        &mut source_cache,
                    )?;
                    stamps.push(stamp);
                    Some((unit.clone(), text))
                })
                .collect()
        } else {
            None
        };
        entry.complete &= units.is_some();
        if let Some(units) = units {
            verified.push(CheckedAnalysis {
                analysis: (entry.run.config.clone(), units),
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
    source_cache: &mut SourceDigestCache,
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
    (decoded && source_cache.sources_match(&header, root))
        .then_some((text, (path, stamp.0, stamp.1)))
}

pub(super) fn accept_published(
    receipts: &mut CompilerReceipts,
    checked: Vec<CheckedAnalysis>,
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
                    .analysis
                    .runs
                    .iter_mut()
                    .find(|entry| entry.run.config == item.analysis.0)
                {
                    entry.complete = false;
                }
                eprintln!("rustc facts: published receipt changed after validation");
                return None;
            }
            Some(item.analysis)
        })
        .collect()
}

#[derive(PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Index {
    operation: Operation,
    /// Every unit wrote the written inventory (each inventory row says so). The seal reads this from the
    /// receipts, so it describes the evidence and not the request that made it.
    written: bool,
    receipts: BTreeMap<String, String>,
}

/// The receipt files of one run: their hashes, written-inventory state, and deduplicated source digests.
pub(super) struct Held {
    pub(super) hashes: BTreeMap<String, String>,
    pub(super) written: bool,
    pub(super) sources: BTreeMap<String, String>,
}

/// The compiler operation that made the receipts. An index of another operation does not parse, so its
/// receipts are never current (AD-3415).
#[derive(PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum Operation {
    CheckRelease,
}

type ValidatedFile = (String, bool, Vec<u8>, BTreeMap<String, String>);

fn valid_file(
    path: &Path,
    job: &Job<'_>,
    config: &str,
    source_cache: &mut SourceDigestCache,
) -> Option<ValidatedFile> {
    let bytes = std::fs::read(path).ok()?;
    let text = std::str::from_utf8(&bytes).ok()?;
    let (header, _, decoded) = load(text)?;
    if !decoded || header["exclude_test_registrations"] != false {
        return None;
    }
    let unit_sources = source_cache.source_digests(&header, Path::new(job.root))?;
    let inputs = unit_sources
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
    // Each unit states in its inventory row whether it wrote the written inventory. A receipt without the
    // statement is not current: no unit can be counted as covered by a guess.
    let written = inventory_written(text)?;
    Some((sha256_hex(&bytes), written, bytes, unit_sources))
}

pub(super) fn receipt_hashes_with_bytes(
    raw: &Path,
    job: &Job<'_>,
    config: &str,
) -> Option<(Held, BTreeMap<String, Vec<u8>>)> {
    let mut hashes = BTreeMap::new();
    let mut files = BTreeMap::new();
    let mut sources = BTreeMap::new();
    let mut written: Option<bool> = None;
    let mut source_cache = SourceDigestCache::default();
    for entry in std::fs::read_dir(raw).ok()? {
        let entry = entry.ok()?;
        let path = entry.path();
        if path.extension()?.to_str()? != "jsonl" {
            return None;
        }
        let (hash, unit_written, bytes, unit_sources) =
            valid_file(&path, job, config, &mut source_cache)?;
        // All units of one run agree. A set that is written for one unit and not for another is partial:
        // it is never sealed and never reused.
        if *written.get_or_insert(unit_written) != unit_written {
            return None;
        }
        let name = entry.file_name().into_string().ok()?;
        hashes.insert(name.clone(), hash);
        files.insert(name, bytes);
        sources.extend(unit_sources);
    }
    let written = written?;
    (!hashes.is_empty()).then_some((
        Held {
            hashes,
            written,
            sources,
        },
        files,
    ))
}

/// The sealed receipts are current and cover the request: the index equals what the files show, and a
/// request for written facts needs receipts that hold them. A request for less is also met by more
/// (the window reader skips the written rows). Gives the written property of the evidence.
pub(super) fn valid(raw: &Path, job: &Job<'_>, config: &str, wants_written: bool) -> Option<bool> {
    // Check the small index file before reading and hashing every receipt and source file.
    let bytes = std::fs::read(raw.with_extension("index")).ok()?;
    let index = serde_json::from_slice::<Index>(&bytes).ok()?;
    if index.operation != Operation::CheckRelease
        || index.receipts.is_empty()
        || (!index.written && wants_written)
    {
        return None;
    }
    let (held, _) = receipt_hashes_with_bytes(raw, job, config)?;
    let current = index
        == Index {
            operation: Operation::CheckRelease,
            written: held.written,
            receipts: held.hashes,
        };
    current.then_some(held.written)
}

/// Publish verified receipt bytes, seal `raw.index`, and copy the sealed index beside `published`.
pub(super) fn publish_and_seal(
    raw: &Path,
    published: &Path,
    units: &[String],
    job: &Job<'_>,
    held: &Held,
    files: &BTreeMap<String, Vec<u8>>,
) -> Option<()> {
    publish_verified(published, units, files)?;
    seal(raw, job, held)?;
    let index = raw.with_extension("index");
    if std::fs::copy(&index, published.with_extension("index")).is_err() {
        let _ = std::fs::remove_file(index);
        return None;
    }
    Some(())
}

pub(super) fn seal(raw: &Path, job: &Job<'_>, expected: &Held) -> Option<()> {
    // Verify raw receipts are byte-for-byte identical to the just-validated set without re-parsing
    // JSON lines, and verify the deduplicated source files still match disk.
    let mut hashes = BTreeMap::new();
    for entry in std::fs::read_dir(raw).ok()? {
        let entry = entry.ok()?;
        let path = entry.path();
        if path.extension()?.to_str()? != "jsonl" {
            return None;
        }
        let bytes = std::fs::read(&path).ok()?;
        hashes.insert(entry.file_name().into_string().ok()?, sha256_hex(&bytes));
    }
    if hashes != expected.hashes {
        return None;
    }
    let files: Vec<[&str; 2]> = expected
        .sources
        .iter()
        .map(|(path, digest)| [path.as_str(), digest.as_str()])
        .collect();
    if !sources_match(&serde_json::json!({ "files": files }), Path::new(job.root)) {
        return None;
    }
    let data = serde_json::to_vec(&Index {
        operation: Operation::CheckRelease,
        written: expected.written,
        receipts: hashes,
    })
    .ok()?;
    if std::fs::write(raw.with_extension("index"), data).is_err() {
        let _ = std::fs::remove_file(raw.with_extension("index"));
        return None;
    }
    Some(())
}

fn check_raw_file(
    path: &Path,
    job: &Job<'_>,
    config: &str,
    expected_schema: u64,
    source_cache: &mut SourceDigestCache,
) -> bool {
    if path.extension().and_then(|ext| ext.to_str()) != Some("jsonl") {
        return false;
    }
    let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
        return false;
    };
    let Ok(text) = std::fs::read_to_string(path) else {
        return false;
    };
    let Some((header, _, decoded)) = load(&text) else {
        return false;
    };
    let field = |key| header.get(key).and_then(Value::as_str).map(str::trim);
    decoded
        && field("k") == Some("build")
        && header.get("schema").and_then(Value::as_u64) == Some(expected_schema)
        && field("unit") == Some(stem)
        && field("cfg") == Some(config)
        && header
            .get("exclude_test_registrations")
            .and_then(Value::as_bool)
            == Some(job.excludes_tests)
        && field("rustc") == Some(job.rustc.trim())
        && field("target_triple") == Some(job.target_triple.trim())
        && field("driver_sha256") == Some(job.driver_sha256.trim())
        && field("cargo_lock_sha256") == Some(job.lock_sha256.trim())
        && source_cache.sources_match(&header, Path::new(job.root))
}

/// True when Pass-1 `raw` receipts already exist and every receipt file matches the current
/// toolchain, driver, Cargo.lock, configuration, test-scope setting, and on-disk source digests.
/// Used to avoid redundant workspace cleans on warm runs while never reusing stale receipts.
pub(super) fn check_raw_fresh(raw: &Path, job: &Job<'_>, config: &str) -> bool {
    let Ok(entries) = std::fs::read_dir(raw) else {
        return false;
    };
    let expected_schema = if job.excludes_tests { 2 } else { 1 };
    let mut source_cache = SourceDigestCache::default();
    let mut count = 0usize;
    for entry in entries {
        let Ok(entry) = entry else {
            return false;
        };
        if !check_raw_file(
            &entry.path(),
            job,
            config,
            expected_schema,
            &mut source_cache,
        ) {
            return false;
        }
        count += 1;
    }
    count > 0
}
