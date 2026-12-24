// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Rust tool inputs for the selected scope.
use crate::producers::interface::{CodeIndex, ToolchainIdentity};
use crate::producers::inventory::CARGO_LOCK;
use crate::refusal::{refused, Refusal};
use crate::rustc_facts::{self, channel, output_of, FactsTools};
use crate::source_inventory::SourceInventory;
use archkeel_facts::identity::sha256_hex;
use std::collections::BTreeMap;
use std::path::Path;

/// Semantic analysis runs only on an explicit request (AD-4454 C).
pub(super) fn navigation_enabled(index: CodeIndex) -> bool {
    index.navigation == Some(true)
}

fn digest(value: &impl serde::Serialize) -> Result<String, Refusal> {
    serde_json::to_vec(value)
        .map(|bytes| sha256_hex(&bytes))
        .map_err(|why| refused("collector", format!("cannot encode Rust identity: {why}")))
}

pub(in crate::producers) fn identity(
    inventory: &mut SourceInventory,
    index: CodeIndex,
) -> Result<ToolchainIdentity, Refusal> {
    // The locks enter the evidence key once, through `ToolchainIdentity::base`; the Code and
    // decision keys contain the evidence key.
    let manifests: BTreeMap<_, _> = inventory
        .entries
        .iter()
        .filter(|(path, _)| CARGO_LOCK.beside(path).is_some())
        .collect();
    let inventory_version = (!manifests.is_empty()).then(|| {
        crate::cargo_metadata::cargo_version()
            .unwrap_or_else(|why| format!("cargo --version unavailable: {why}"))
    });
    let enabled = navigation_enabled(index);
    let library = enabled.then(rust_navigation_available).flatten();
    let code = Some(digest(&(enabled, library))?);
    let compiler = if crate::rustc_facts_preparation::build_allowed() {
        Some(digest(&(
            rustc_facts::sha256(),
            channel(),
            &manifests,
            format!("{}-{}", std::env::consts::ARCH, std::env::consts::OS),
        ))?)
    } else {
        None
    };
    if let Some(version) = inventory_version {
        inventory.digest = digest(&(&inventory.entries, version))?;
    }
    Ok(ToolchainIdentity {
        base: None,
        code,
        compiler,
    })
}

/// Return the `rust-src` standard library path when installed for the pinned toolchain.
pub(super) fn rust_navigation_available() -> Option<String> {
    let sysroot = output_of(
        &FactsTools::system(),
        &["run", channel()?, "rustc", "--print", "sysroot"],
    )
    .ok()??;
    let path = Path::new(sysroot.trim()).join("lib/rustlib/src/rust/library");
    path.join("std/src/lib.rs")
        .is_file()
        .then(|| path.to_string_lossy().into_owned())
}
