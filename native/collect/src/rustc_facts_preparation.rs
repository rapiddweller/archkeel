// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Prepare compiler facts for a Rust scan.

use crate::refusal::{refused, Refusal};
use crate::{config, facts_lock, repository, rustc_facts};
use archkeel_facts::type_reach::{FactsRefusal, RefusalCause};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// The descriptor of produced facts: what the Rust worker verifies (`ARCHKEEL_TYPE_REACH`).
pub(crate) fn descriptor_of(made: &rustc_facts::FactsProduced) -> Value {
    let configs: Vec<Value> = made
        .runs
        .iter()
        .map(|run| json!({"name": run.config.cfg_name(), "dir": run.dir, "units": run.units, "seconds": run.elapsed.as_secs_f64()}))
        .collect();
    json!({"rustc": made.rustc, "target_triple": made.target_triple, "driver_sha256": made.driver_sha256, "cargo_lock_sha256": made.cargo_lock_sha256, "members": made.members, "configs": configs, "indirect": made.indirect})
}

/// The legacy type-reach checks need the premise (AD-1047). The production build does not (AD-2260).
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

pub(crate) fn lock_facts_cache() -> Result<(PathBuf, facts_lock::Guard), Refusal> {
    let base = std::env::var_os("ARCHKEEL_FACTS_CACHE")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .map(|home| PathBuf::from(home).join(".cache/archkeel/rustc-facts"))
        })
        .ok_or_else(|| refused("type reach", "no cache directory: set ARCHKEEL_FACTS_CACHE"))?;
    std::fs::create_dir_all(&base)
        .map_err(|why| refused("type reach", format!("cannot create cache: {why}")))?;
    let lock = facts_lock::acquire(&base)
        .map_err(|why| refused("type reach", format!("cannot lock cache: {why}")))?;
    Ok((base, lock))
}

pub(crate) fn rust_facts_descriptor(
    root: &repository::Root,
    config: &config::Config,
) -> Result<(PathBuf, facts_lock::Guard), Refusal> {
    let (base, lock) = lock_facts_cache()?;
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
    let text = if build_allowed() {
        let tools = rustc_facts::FactsTools::system();
        let produced = tools.produce_for_scan(root.path(), &manifest, &base, legacy);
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
    static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let unique = COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = base.join("descriptors");
    let path = dir.join(format!("{}-{unique}.json", std::process::id()));
    std::fs::create_dir_all(&dir)
        .and_then(|()| std::fs::write(&path, text.to_string()))
        .map_err(|why| refused("type reach", format!("cannot write the descriptor: {why}")))?;
    Ok((path, lock))
}
