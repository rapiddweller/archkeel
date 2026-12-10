// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Validate and seal persistent compiler check and analysis receipts before Cargo can reuse them.

use archkeel_facts::identity::sha256_hex;
use archkeel_facts::indirect_calls::inventory_written;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::rustc_facts_job::Job;
use crate::rustc_facts_members::{Members, TargetRole};
use crate::rustc_facts_records::{load, source_digests, sources_match};

/// Cache SHA-256 digests of repository source files within one synchronous verification pass.
#[derive(Default)]
pub(super) struct SourceDigestCache {
    digests: BTreeMap<String, String>,
}

impl SourceDigestCache {
    /// Drop cached source digests after a compiler invocation that may race with disk writes.
    pub(super) fn clear(&mut self) {
        self.digests.clear();
    }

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

/// Remove a stale `.index` sidecar without failing when none exists.
pub(super) fn remove_index(raw: &Path) -> Option<()> {
    match std::fs::remove_file(raw.with_extension("index")) {
        Ok(()) => Some(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Some(()),
        Err(_) => None,
    }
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

/// Read the sealed receipt hashes from an analysis `.index` file for `recheck_published`.
pub(super) fn read_index_receipts(index_path: &Path) -> Option<BTreeMap<String, String>> {
    let bytes = std::fs::read(index_path).ok()?;
    let index = serde_json::from_slice::<Index>(&bytes).ok()?;
    Some(index.receipts)
}

#[derive(PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Index {
    operation: Operation,
    /// Every unit wrote the written inventory (each inventory row says so). The seal reads this from the
    /// receipts, so it describes the evidence and not the request that made it.
    written: bool,
    manifests_sha256: String,
    receipts: BTreeMap<String, String>,
    targets: Vec<(String, String, usize)>,
}

#[derive(PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct CheckIndex {
    operation: Operation,
    excludes_tests: bool,
    manifests_sha256: String,
    receipts: BTreeMap<String, String>,
    units: Vec<String>,
}

/// The receipt files of one run: their hashes, written-inventory state, deduplicated source digests, and targets.
pub(super) struct Held {
    pub(super) hashes: BTreeMap<String, String>,
    pub(super) written: bool,
    pub(super) sources: BTreeMap<String, String>,
    pub(super) targets: Vec<(String, String, usize)>,
}

/// Validated `raw` receipt set: metadata, raw bytes keyed by `.jsonl` filename, and sorted unit names.
pub(super) struct ScannedRaw {
    pub(super) held: Held,
    pub(super) files: BTreeMap<String, Vec<u8>>,
    pub(super) units: Vec<String>,
}

/// Verified check receipt units and raw bytes ready to publish without re-running Cargo.
pub(super) type ValidCheck = (Vec<String>, BTreeMap<String, Vec<u8>>);

/// Verified analysis receipt bytes and index ready to publish without re-running Cargo.
pub(super) struct ValidRun {
    pub(super) units: Vec<String>,
    pub(super) files: BTreeMap<String, Vec<u8>>,
    pub(super) index_bytes: Vec<u8>,
}

/// The compiler operation that made the receipts. An index of another operation does not parse, so its
/// receipts are never current (AD-3415).
#[derive(PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum Operation {
    CheckRelease,
    CheckDev,
}

/// Digest the root manifest (including virtual workspace roots) and all member `Cargo.toml` files.
pub(super) fn manifests_sha256(root_manifest: &Path, members: &Members) -> Option<String> {
    let mut paths = BTreeSet::new();
    paths.insert(root_manifest.canonicalize().ok()?);
    for path in &members.manifests {
        paths.insert(Path::new(path).canonicalize().ok()?);
    }
    let mut all = Vec::new();
    for path in paths {
        let bytes = std::fs::read(&path).ok()?;
        let text = path.to_string_lossy();
        all.extend_from_slice(format!("{text}\0{}\0", bytes.len()).as_bytes());
        all.extend_from_slice(&bytes);
    }
    Some(sha256_hex(&all))
}

struct UnitExpectation<'a> {
    config: &'a str,
    schema: u64,
    excludes_tests: bool,
    analysis: bool,
}

fn validate_unit<'a>(
    bytes: &'a [u8],
    stem: &str,
    expect: &UnitExpectation<'_>,
    job: &Job<'_>,
    source_cache: &mut SourceDigestCache,
) -> Option<(Value, &'a str, BTreeMap<String, String>)> {
    let text = std::str::from_utf8(bytes).ok()?;
    let (header, _, decoded) = load(text)?;
    let field = |key| header.get(key).and_then(Value::as_str).map(str::trim);
    let test_ok = !expect.analysis || header.get("test")?.as_bool() == Some(false);
    let matches_job = decoded
        && test_ok
        && field("k") == Some("build")
        && header.get("schema").and_then(Value::as_u64) == Some(expect.schema)
        && field("unit") == Some(stem)
        && field("cfg") == Some(expect.config)
        && header
            .get("exclude_test_registrations")
            .and_then(Value::as_bool)
            == Some(expect.excludes_tests)
        && field("rustc") == Some(job.rustc.trim())
        && field("target_triple") == Some(job.target_triple.trim())
        && field("driver_sha256") == Some(job.driver_sha256.trim())
        && field("cargo_lock_sha256") == Some(job.lock_sha256.trim());
    if !matches_job {
        return None;
    }
    let unit_sources = source_cache.source_digests(&header, Path::new(job.root))?;
    let all_match = header.get("files")?.as_array()?.iter().all(|file| {
        file.as_array()
            .and_then(|pair| Some((pair.first()?.as_str()?, pair.get(1)?.as_str()?)))
            .is_some_and(|(p, expected)| unit_sources.get(p).is_some_and(|a| a == expected))
    });
    all_match.then_some((header, text, unit_sources))
}

fn scan_raw_dir(
    raw: &Path,
    expect: &UnitExpectation<'_>,
    job: &Job<'_>,
    source_cache: &mut SourceDigestCache,
) -> Option<ScannedRaw> {
    let mut hashes = BTreeMap::new();
    let mut files = BTreeMap::new();
    let mut sources = BTreeMap::new();
    let mut targets_map = BTreeMap::new();
    let mut units = Vec::new();
    let mut written: Option<bool> = None;
    for entry in std::fs::read_dir(raw).ok()? {
        let entry = entry.ok()?;
        let path = entry.path();
        if path.extension()?.to_str()? != "jsonl" {
            return None;
        }
        let stem = path.file_stem()?.to_str()?.to_owned();
        let name = entry.file_name().into_string().ok()?;
        let bytes = std::fs::read(&path).ok()?;
        let (header, text, unit_sources) = validate_unit(&bytes, &stem, expect, job, source_cache)?;
        if expect.analysis {
            // All units of one run agree. A partial written set is never sealed or reused.
            let unit_written = inventory_written(text)?;
            if *written.get_or_insert(unit_written) != unit_written {
                return None;
            }
            let target = (
                header.get("crate")?.as_str()?.to_owned(),
                header.pointer("/artifact_sources/0")?.as_str()?.to_owned(),
            );
            *targets_map.entry(target).or_insert(0usize) += 1;
        }
        hashes.insert(name.clone(), sha256_hex(&bytes));
        files.insert(name, bytes);
        units.push(stem);
        sources.extend(unit_sources);
    }
    units.sort_unstable();
    let targets = targets_map
        .into_iter()
        .map(|((k, r), c)| (k, r, c))
        .collect();
    let held = Held {
        hashes,
        written: if expect.analysis { written? } else { false },
        sources,
        targets,
    };
    (!held.hashes.is_empty()).then_some(ScannedRaw { held, files, units })
}

pub(super) fn receipt_hashes_with_bytes(
    raw: &Path,
    job: &Job<'_>,
    config: &str,
    source_cache: &mut SourceDigestCache,
) -> Option<ScannedRaw> {
    let expect = UnitExpectation {
        config,
        schema: 1,
        excludes_tests: false,
        analysis: true,
    };
    scan_raw_dir(raw, &expect, job, source_cache)
}

fn all_lib_targets_covered(job: &Job<'_>, targets: &[(String, String, usize)]) -> bool {
    job.members
        .roots
        .values()
        .flat_map(|roots| roots.iter())
        .filter(|(_, role)| matches!(role, TargetRole::Other))
        .all(|(root_src, _)| {
            root_src
                .strip_prefix(job.root)
                .is_some_and(|rel| targets.iter().any(|(_, r, c)| *c > 0 && r == rel))
        })
}

/// The sealed receipts are current and cover the request: the index equals what the files show, and a
/// request for written facts needs receipts that hold them. A request for less is also met by more
/// (the window reader skips the written rows).
pub(super) fn valid(
    raw: &Path,
    job: &Job<'_>,
    config: &str,
    wants_written: bool,
    manifests_sha: &str,
    source_cache: &mut SourceDigestCache,
) -> Option<ValidRun> {
    if manifests_sha.is_empty() {
        return None;
    }
    // Check the small index file before reading and hashing every receipt and source file.
    let index_bytes = std::fs::read(raw.with_extension("index")).ok()?;
    let index = serde_json::from_slice::<Index>(&index_bytes).ok()?;
    if index.operation != Operation::CheckRelease
        || index.receipts.is_empty()
        || index.targets.is_empty()
        || index.manifests_sha256 != manifests_sha
        || (!index.written && wants_written)
    {
        return None;
    }
    let ScannedRaw { held, files, units } =
        receipt_hashes_with_bytes(raw, job, config, source_cache)?;
    if !all_lib_targets_covered(job, &held.targets) {
        return None;
    }
    let current = index
        == Index {
            operation: Operation::CheckRelease,
            written: held.written,
            manifests_sha256: manifests_sha.to_owned(),
            receipts: held.hashes,
            targets: held.targets,
        };
    current.then_some(ValidRun {
        units,
        files,
        index_bytes,
    })
}

/// Publish verified receipt bytes, seal `raw.index`, and copy the sealed index beside `published`.
pub(super) fn publish_and_seal(
    raw: &Path,
    published: &Path,
    units: &[String],
    job: &Job<'_>,
    held: &Held,
    files: &BTreeMap<String, Vec<u8>>,
    manifests_sha: &str,
) -> Option<()> {
    if manifests_sha.is_empty() {
        return None;
    }
    publish_verified(published, units, files)?;
    let index_data = Index {
        operation: Operation::CheckRelease,
        written: held.written,
        manifests_sha256: manifests_sha.to_owned(),
        receipts: held.hashes.clone(),
        targets: held.targets.clone(),
    };
    write_sealed_index(raw, Path::new(job.root), held, &index_data)?;
    let index = raw.with_extension("index");
    if std::fs::copy(&index, published.with_extension("index")).is_err() {
        let _ = std::fs::remove_file(index);
        return None;
    }
    Some(())
}

fn write_sealed_index<T: serde::Serialize>(
    raw: &Path,
    root: &Path,
    expected: &Held,
    index: &T,
) -> Option<()> {
    // Verify raw receipts are byte-for-byte identical to the just-validated set without re-parsing
    // JSON lines, and verify the deduplicated source files still match disk directly (TOCTOU guard).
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
    if !sources_match(&serde_json::json!({ "files": files }), root) {
        return None;
    }
    let data = serde_json::to_vec(index).ok()?;
    if std::fs::write(raw.with_extension("index"), data).is_err() {
        let _ = std::fs::remove_file(raw.with_extension("index"));
        return None;
    }
    Some(())
}

/// Validate sealed Pass-1 `raw` receipts against the current job, manifests, and source digests.
pub(super) fn valid_check_raw(
    raw: &Path,
    job: &Job<'_>,
    config: &str,
    manifests_sha: &str,
    source_cache: &mut SourceDigestCache,
) -> Option<ValidCheck> {
    if manifests_sha.is_empty() {
        return None;
    }
    let index_bytes = std::fs::read(raw.with_extension("index")).ok()?;
    let index = serde_json::from_slice::<CheckIndex>(&index_bytes).ok()?;
    if index.operation != Operation::CheckDev
        || index.excludes_tests != job.excludes_tests
        || index.manifests_sha256 != manifests_sha
        || index.units.is_empty()
    {
        return None;
    }
    let expect = UnitExpectation {
        config,
        schema: if job.excludes_tests { 2 } else { 1 },
        excludes_tests: job.excludes_tests,
        analysis: false,
    };
    let ScannedRaw { held, files, units } = scan_raw_dir(raw, &expect, job, source_cache)?;
    (held.hashes == index.receipts && units == index.units).then_some((units, files))
}

/// Seal Pass-1 `raw` receipts after a clean `cargo check` so warm runs can skip re-checking.
pub(super) fn seal_check_raw(
    raw: &Path,
    job: &Job<'_>,
    config: &str,
    units: &[String],
    manifests_sha: &str,
) -> Option<()> {
    if manifests_sha.is_empty() || units.is_empty() {
        return None;
    }
    let expect = UnitExpectation {
        config,
        schema: if job.excludes_tests { 2 } else { 1 },
        excludes_tests: job.excludes_tests,
        analysis: false,
    };
    // Fresh cache after `cargo check` completes so concurrent source edits are never masked.
    let mut post_cache = SourceDigestCache::default();
    let ScannedRaw {
        held,
        units: found_units,
        ..
    } = scan_raw_dir(raw, &expect, job, &mut post_cache)?;
    let mut sorted_units = units.to_vec();
    sorted_units.sort_unstable();
    if found_units != sorted_units {
        return None;
    }
    let index = CheckIndex {
        operation: Operation::CheckDev,
        excludes_tests: job.excludes_tests,
        manifests_sha256: manifests_sha.to_owned(),
        receipts: held.hashes.clone(),
        units: sorted_units,
    };
    write_sealed_index(raw, Path::new(job.root), &held, &index)
}
