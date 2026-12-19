// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Test-only binary helper that invokes `archkeel_store::write_base_store` for cross-language lock tests.

#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::process::ExitCode;

use archkeel_store::{
    write_base_store, ArtifactKind, BaseStoreInput, BaseTables, SnapshotMeta, StorePlan,
};

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [cache_root, repo_hash, final_path, max_cache, max_gen, ev_key, dec_key] = args.as_slice()
    else {
        return Err(
            "usage: store-evict-probe <cache_root> <repo_hash> <final_path> <max_cache_bytes> <max_gen_bytes> <evidence_key> <decision_key>"
                .to_owned(),
        );
    };
    let max_cache_bytes: u64 = max_cache
        .parse()
        .map_err(|err| format!("invalid max_cache_bytes: {err}"))?;
    let max_generation_bytes: u64 = max_gen
        .parse()
        .map_err(|err| format!("invalid max_gen_bytes: {err}"))?;
    let plan = StorePlan {
        cache_root: PathBuf::from(cache_root),
        repo_hash: repo_hash.clone(),
        final_path: PathBuf::from(final_path),
        max_cache_bytes,
        max_generation_bytes,
    };
    let receipt = write_base_store(
        &plan,
        BaseStoreInput {
            meta: SnapshotMeta {
                artifact_kind: ArtifactKind::Verification,
                evidence_key: ev_key,
                decision_key: Some(dec_key),
                code_key: None,
                compiler_evidence_key: Some("none"),
                eval_build: Some("probe-eval"),
                root: "/repo",
                contract_revision: Some("rev-probe"),
                contract_digest: Some("dig-probe"),
                built_at_head: Some("0123456789abcdef0123456789abcdef01234567"),
                built_dirty: Some(false),
                system_id: None,
                system_name: None,
                limitations_recorded: true,
                config_path: "archkeel.toml",
                system_mode: false,
            },
            tables: &BaseTables::default(),
        },
    )
    .map_err(|err| err.to_string())?;
    println!(
        "bytes={}\nreclaimed_bytes={}",
        receipt.bytes, receipt.reclaimed_bytes
    );
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(reason) => {
            eprintln!("store-evict-probe: {reason}");
            ExitCode::FAILURE
        }
    }
}
