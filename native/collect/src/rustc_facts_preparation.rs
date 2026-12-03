// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Prepare compiler facts for a Rust scan.

use crate::refusal::{refused, Refusal};
use crate::rustc_facts_command::WorkspaceMetadata;
use crate::{config, repository, rustc_facts, rustc_facts_cache, rustc_facts_members};
use archkeel_facts::envelope::Profile;
use archkeel_facts::type_reach::{FactsRefusal, RefusalCause};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// The descriptor of produced facts: what the Rust worker verifies (`ARCHKEEL_TYPE_REACH`).
pub(crate) fn descriptor_of(made: &rustc_facts::FactsProduced) -> Value {
    let configs: Vec<Value> = made
        .runs
        .iter()
        .map(|run| json!({"name": run.config.cfg_name(), "dir": run.dir, "units": run.units}))
        .collect();
    json!({"rustc": made.rustc, "target_triple": made.target_triple, "driver_sha256": made.driver_sha256, "cargo_lock_sha256": made.cargo_lock_sha256, "members": made.members, "configs": configs, "indirect": made.indirect})
}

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

pub(crate) struct ScanReceipts(PathBuf);

impl ScanReceipts {
    pub(crate) fn descriptor(&self) -> PathBuf {
        self.0.join("descriptor.json")
    }
}

impl Drop for ScanReceipts {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub(crate) fn prepare_rust_inputs(
    root: &repository::Root,
    config: &config::Config,
) -> Result<(Option<ScanReceipts>, Option<String>), Refusal> {
    if config.profile != Profile::Rust {
        return Ok((None, None));
    }
    let tools = rustc_facts::FactsTools::system();
    let mut metadata = WorkspaceMetadata::new(&tools.rustup, rustc_facts::channel());
    let build = build_allowed();
    let descriptor = (config.rust_type_reach || build)
        .then(|| rust_facts_descriptor(root, config, &tools, build, &mut metadata))
        .transpose()?;
    let members = rustc_facts_members::for_worker(root.path(), &config.roots, build, &mut metadata);
    Ok((descriptor, Some(members)))
}

fn rust_facts_descriptor(
    root: &repository::Root,
    config: &config::Config,
    tools: &rustc_facts::FactsTools,
    build: bool,
    metadata: &mut WorkspaceMetadata<'_>,
) -> Result<ScanReceipts, Refusal> {
    let base = facts_cache()?;
    let receipts = ScanReceipts(
        rustc_facts_cache::receipt_dir(&base)
            .map_err(|why| refused("type reach", format!("cannot reserve receipts: {why}")))?,
    );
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
    let text = if build {
        let produced = rustc_facts::produce_for_scan(
            tools,
            root.path(),
            &manifest,
            &base,
            &receipts.0,
            legacy,
            metadata,
        );
        let (mut text, failure) = match produced {
            Ok(made) => (descriptor_of(&made), made.legacy_failure),
            Err(cause) => (json!({}), Some(cause)),
        };
        if let Some(refusal) = missing
            .map(|why| FactsRefusal::new(RefusalCause::MissingPremise, why))
            .or_else(|| failure.map(|cause| cause.refusal()))
        {
            text["unavailable"] = json!(refusal);
        }
        text
    } else {
        json!({"unavailable": FactsRefusal::new(RefusalCause::OperatorNotAllowed, NOT_ALLOWED)})
    };
    std::fs::write(receipts.descriptor(), text.to_string())
        .map_err(|why| refused("type reach", format!("cannot write the descriptor: {why}")))?;
    Ok(receipts)
}
