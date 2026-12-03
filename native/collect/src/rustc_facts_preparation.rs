// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Prepare compiler facts for a Rust scan.

use crate::refusal::{refused, Refusal};
use crate::{config, repository, rustc_facts, rustc_facts_cache};
use archkeel_facts::type_reach::{CompilerReceipts, FactsRefusal, RefusalCause};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// The written inventory requested by `scan.rust_type_reach` needs the premise.
fn premise_missing(root: &Path, contract: &str) -> Option<String> {
    let word = archkeel_facts::type_reach::PREMISE;
    let read = std::fs::read(root.join(contract)).ok();
    let parsed = read.and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
    let premises = parsed
        .as_ref()
        .and_then(|c| c["declarations"]["premises"].as_array());
    let declared = premises.is_some_and(|all| all.iter().any(|p| p["name"] == word));
    (!declared).then(|| format!("the contract does not declare the premise {word}"))
}

/// AD-1130: the one operator permission to compile the scanned repository. Only the process
/// environment can grant it. No file of the repository can, and the sealed Cargo run does not inherit it.
pub(crate) const ALLOW_BUILD: &str = "ARCHKEEL_ALLOW_BUILD";

/// The typed gap when the repository asks for compilation and the operator did not allow it.
const NOT_ALLOWED: &str = "type reach not allowed by the operator";

pub(crate) fn build_allowed() -> bool {
    std::env::var_os(ALLOW_BUILD).is_some_and(|value| value == "1")
}

pub(crate) fn facts_cache() -> Result<PathBuf, Refusal> {
    let base = std::env::var_os("ARCHKEEL_FACTS_CACHE")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .map(|home| PathBuf::from(home).join(".cache/archkeel/rustc-facts"))
        })
        .ok_or_else(|| refused("type reach", "no cache directory: set ARCHKEEL_FACTS_CACHE"))?;
    std::fs::create_dir_all(&base)
        .and_then(|()| base.canonicalize())
        .map_err(|why| refused("type reach", format!("cannot open cache: {why}")))
}

pub(crate) struct ScanReceipts {
    directory: PathBuf,
    pub(crate) receipts: Option<CompilerReceipts>,
    pub(crate) check_refusal: Option<FactsRefusal>,
}

impl Drop for ScanReceipts {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

pub(crate) fn prepare_compiler_receipts(
    root: &repository::Root,
    config: &config::Config,
) -> Result<ScanReceipts, Refusal> {
    let base = facts_cache()?;
    let directory = rustc_facts_cache::receipt_dir(&base)
        .map_err(|why| refused("type reach", format!("cannot reserve receipts: {why}")))?;
    let manifest = config
        .roots
        .iter()
        .map(|r| root.path().join(r).join("Cargo.toml"))
        .find(|m| m.is_file())
        .unwrap_or_else(|| root.path().join("Cargo.toml"));
    let missing = config
        .rust_type_reach
        .then(|| premise_missing(root.path(), &config.contract))
        .flatten();
    let legacy =
        (config.rust_type_reach && missing.is_none()).then_some(config.exclude_test_sources);
    let (receipts, check_refusal) = if build_allowed() {
        let tools = rustc_facts::FactsTools::system();
        let produced = tools.produce_for_scan(root.path(), &manifest, &base, &directory, legacy);
        let (receipts, failure) = match produced {
            Ok((made, failure)) => (Some(made), failure),
            Err(cause) => (None, Some(cause)),
        };
        let refusal = missing
            .map(|why| FactsRefusal::new(RefusalCause::MissingPremise, why))
            .or_else(|| failure.map(|cause| cause.refusal()));
        (receipts, refusal)
    } else {
        (
            None,
            Some(FactsRefusal::new(
                RefusalCause::OperatorNotAllowed,
                NOT_ALLOWED,
            )),
        )
    };
    Ok(ScanReceipts {
        directory,
        receipts,
        check_refusal,
    })
}
