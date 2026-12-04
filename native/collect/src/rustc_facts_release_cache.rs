// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Validate the persistent production receipts before Cargo can reuse them.

use archkeel_facts::identity::sha256_hex;
use std::collections::BTreeMap;
use std::path::{Component, Path};

use crate::rustc_facts_job::Job;
use crate::rustc_facts_records::{check_header, load, ReceiptIdentity};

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

fn digest(path: &Path) -> Option<String> {
    Some(sha256_hex(&std::fs::read(path).ok()?))
}

fn valid_file(path: &Path, job: &Job<'_>, config: &str) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    let text = std::str::from_utf8(&bytes).ok()?;
    let (header, _, decoded) = load(text)?;
    if !decoded || header["exclude_test_registrations"] != false {
        return None;
    }
    let files = header["files"].as_array()?;
    if files.is_empty() {
        return None;
    }
    let mut source_digests = BTreeMap::new();
    for file in files {
        let pair = file.as_array()?;
        if pair.len() != 2 {
            return None;
        }
        let text = pair[0].as_str()?;
        let name = Path::new(text);
        if !name
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
        {
            return None;
        }
        source_digests.insert(text, digest(&Path::new(job.root).join(name))?);
    }
    let inputs = source_digests
        .iter()
        .map(|(path, digest)| (*path, digest.as_str()))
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

fn receipt_hashes(raw: &Path, job: &Job<'_>, config: &str) -> Option<BTreeMap<String, String>> {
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
) -> Option<BTreeMap<String, String>> {
    let hashes = receipt_hashes(raw, job, config)?;
    let data = serde_json::to_vec(&Index {
        profile: Profile::Release,
        keep_written,
        receipts: hashes.clone(),
    })
    .ok()?;
    std::fs::write(raw.with_extension("index"), data).ok()?;
    Some(hashes)
}
