// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The Rust collector of ArchKeel (AD-406).

#![forbid(unsafe_code)]
#![deny(unreachable_pub)]

mod analyzer;
#[cfg(test)]
#[path = "../tests/unit/attribute_gap_tests.rs"]
mod attribute_gap_tests;
mod attrs;
mod builder;
mod call_sources;
mod calls;
mod claims;
mod collect;
mod declared;
mod definitions;
mod derive_identity;
mod derive_imports;
mod edges;
mod edges_extracted;
#[cfg(test)]
#[path = "../tests/unit/known_derive_tests.rs"]
mod known_derive_tests;
mod macro_identity;
mod macro_items;
mod macro_public;
mod manifest_lines;
mod module_edges;
mod modules;
mod names;
mod nesting;
mod net;
mod paths;
mod plant;
mod registry;
mod reply;
mod resolve;
mod routes;
mod scan;
mod site;
mod source;
mod std_macros;
#[cfg(test)]
#[path = "../tests/unit/super_import_tests.rs"]
mod super_import_tests;
mod symbols;
#[cfg(test)]
#[path = "../tests/unit/test_cargo.rs"]
mod test_cargo;
mod test_scope;
mod tokens;
mod tree;
mod type_reach;
mod type_reach_facts;
mod type_reach_written;
mod workspace;

use archkeel_facts::envelope::{test_features, CollectionState, Provenance, Reply};
use archkeel_facts::protocol::Version;
use archkeel_facts::request::RustRequest;
use archkeel_facts::type_reach::{CompilerReceipts, FactsRefusal};

pub use crate::analyzer::{navigation_worker, NAVIGATION_MEMORY_BYTES};
pub use crate::claims::{check, LiveScan};
pub use crate::workspace::WorkspaceMembers;

/// Test features read planted faults, so `archkeel-runner` refuses a build with one (AD-406).
pub const TEST_FEATURES: &[&str] = test_features(cfg!(feature = "dump"));

/// The provenance of this build: the collector of its profile with the code digest of the workspace.
pub fn provenance() -> Provenance {
    archkeel_facts::native_provenance!(Rust)
}

/// The written callers of one name in one file: line and function of each call, and the lines of
/// the unread macros that write the name. Syntax only: nothing is resolved.
pub fn written_callers(text: &str, name: &str) -> Result<scan::callers::Callers, String> {
    scan::callers::written(text, name)
}

/// The compressed reply of the subprocess path.
pub fn encoded_reply(
    request: &RustRequest,
    provenance: Provenance,
    version: Version,
) -> Result<Vec<u8>, String> {
    collect::collect(request, provenance, None, None, &[]).encode(version)
}

/// The linked reply and measured source-call coverage. Unselected navigation has no measurement.
/// This state stays outside the frozen wire reply.
pub fn typed_reply(
    request: &RustRequest,
    provenance: Provenance,
    version: Version,
    receipts: Option<Result<&CompilerReceipts, &FactsRefusal>>,
    members: Option<Result<WorkspaceMembers, String>>,
    analysis: &[(
        archkeel_facts::type_reach::Config,
        std::collections::BTreeMap<String, String>,
    )],
) -> Result<(Reply, Option<CollectionState>), String> {
    let collected = collect::collect(request, provenance, receipts, members, analysis);
    let navigation = collected.navigation_state;
    Ok((collected.typed(version)?, navigation))
}
