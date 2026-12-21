// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Rust tool inputs for the selected scope.
use crate::refusal::{refused, Refusal};
use crate::rustc_facts::{self, channel, output_of, FactsTools};
use archkeel_facts::identity::sha256_hex;
use std::path::Path;

fn digest(value: &impl serde::Serialize) -> Result<String, Refusal> {
    serde_json::to_vec(value)
        .map(|bytes| sha256_hex(&bytes))
        .map_err(|why| refused("collector", format!("cannot encode Rust identity: {why}")))
}

pub(super) fn contribute(
    scope: &mut crate::producers::interface::Scope<'_>,
) -> Result<(), Refusal> {
    let inventory = &mut scope.inventory;
    if !inventory.cargo_manifest_digests.is_empty() {
        let version = crate::cargo_metadata::cargo_version()
            .unwrap_or_else(|why| format!("cargo --version unavailable: {why}"));
        inventory.digest = digest(&(&inventory.entries, version))?;
    }
    let enabled = scope.navigation != Some(false);
    let library = enabled.then(rust_navigation_available).flatten();
    scope.identity.code = Some(digest(&(enabled, library, &inventory.cargo_lock_digests))?);
    if crate::rustc_facts_preparation::build_allowed() {
        scope.identity.compiler = Some(digest(&(
            rustc_facts::sha256(),
            channel(),
            &inventory.cargo_lock_digests,
            &inventory.cargo_manifest_digests,
            format!("{}-{}", std::env::consts::ARCH, std::env::consts::OS),
        ))?);
    }
    Ok(())
}

/// Return the `rust-src` standard library path when installed for the pinned toolchain.
pub(crate) fn rust_navigation_available() -> Option<String> {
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
