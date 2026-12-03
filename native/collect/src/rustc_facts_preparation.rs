// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Prepare compiler facts for a Rust scan.

use crate::refusal::{refused, Refusal};
use crate::rustc_facts_command::WorkspaceMetadata;
use crate::{config, repository, rustc_facts, rustc_facts_cache, rustc_facts_members};
use archkeel_facts::envelope::Profile;
use archkeel_facts::type_reach::{CompilerReceipts, FactsRefusal, RefusalCause, PREMISE};
use archkeel_rust_collector::WorkspaceMembers;
use std::path::PathBuf;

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

#[derive(Default)]
pub(crate) struct RustInputs {
    pub(crate) receipts: Option<ScanReceipts>,
    pub(crate) members: Option<Result<WorkspaceMembers, String>>,
}

pub(crate) fn prepare_rust_inputs(
    root: &repository::Root,
    config: &config::Config,
    rust_type_reach_premise: bool,
) -> Result<RustInputs, Refusal> {
    if config.profile != Profile::Rust {
        return Ok(RustInputs::default());
    }
    let tools = rustc_facts::FactsTools::system();
    let mut metadata = WorkspaceMetadata::new(&tools.rustup, rustc_facts::channel());
    let build = build_allowed();
    let receipts = (config.rust_type_reach || build)
        .then(|| {
            prepare_compiler_receipts(
                root,
                config,
                rust_type_reach_premise,
                &tools,
                build,
                &mut metadata,
            )
        })
        .transpose()?;
    let members = rustc_facts_members::for_scan(root.path(), &config.roots, build, &mut metadata);
    Ok(RustInputs {
        receipts,
        members: Some(members),
    })
}

fn prepare_compiler_receipts(
    root: &repository::Root,
    config: &config::Config,
    rust_type_reach_premise: bool,
    tools: &rustc_facts::FactsTools,
    build: bool,
    metadata: &mut WorkspaceMetadata<'_>,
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
    let missing = config.rust_type_reach && !rust_type_reach_premise;
    let legacy =
        (config.rust_type_reach && rust_type_reach_premise).then_some(config.exclude_test_sources);
    let (receipts, check_refusal) = if build {
        let produced = rustc_facts::produce_for_scan(
            tools,
            root.path(),
            &manifest,
            &base,
            &directory,
            legacy,
            metadata,
        );
        let (receipts, failure) = match produced {
            Ok((made, failure)) => (Some(made), failure),
            Err(cause) => (None, Some(cause)),
        };
        let refusal = missing
            .then(|| {
                FactsRefusal::new(
                    RefusalCause::MissingPremise,
                    format!("the contract does not declare the premise {PREMISE}"),
                )
            })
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
