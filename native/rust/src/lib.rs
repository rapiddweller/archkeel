// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The Rust collector library and the subprocess producer share one collection (AD-406).

#![forbid(unsafe_code)]
#![deny(unreachable_pub)]

#[cfg(test)]
mod attribute_gap_tests;
mod attrs;
mod builder;
mod calls;
mod collect;
mod crates;
mod declared;
mod definitions;
mod derive_identity;
mod derive_imports;
mod edges;
mod edges_extracted;
mod impl_edges;
mod impl_globs;
#[cfg(test)]
mod known_derive_tests;
mod macro_identity;
mod macro_items;
mod macro_public;
mod manifest;
mod manifest_lines;
mod module_edges;
mod modules;
mod names;
mod nesting;
mod net;
mod paths;
mod plant;
mod registry;
mod registry_overrides;
mod reply;
mod resolve;
mod routes;
mod scan;
mod site;
mod source;
mod std_macros;
mod symbols;
mod test_scope;
mod tokens;
mod toml;
mod tree;
pub mod type_reach;
mod type_reach_artifacts;
pub mod type_reach_facts;
pub mod type_reach_filter;
pub mod type_reach_fold;
mod type_reach_format;
pub mod type_reach_model;
mod type_reach_written;

use archkeel_facts::envelope::{test_features, Provenance, Reply};
use archkeel_facts::request::RustRequest;
use archkeel_wire::protocol::Version;

/// Test features read planted faults, so `archkeel-collect` refuses a build with one (AD-406).
pub const TEST_FEATURES: &[&str] = test_features(cfg!(feature = "dump"));

/// The provenance of this build: the collector of its profile with the code digest of the workspace.
pub fn provenance() -> Provenance {
    archkeel_facts::native_provenance!(Rust)
}

/// The compressed reply of the subprocess path.
pub fn encoded_reply(
    request: &RustRequest,
    provenance: Provenance,
    version: Version,
) -> Result<Vec<u8>, String> {
    collect::collect(request, provenance).encode(version)
}

/// The same records through the typed sink, without reply bytes from a caller.
pub fn typed_reply(
    request: &RustRequest,
    provenance: Provenance,
    version: Version,
) -> Result<Reply, String> {
    collect::collect(request, provenance).typed(version)
}
