// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The native TypeScript collector of Archkeel as a library (AD-406).
//!
//! The core reads the typed reply. The encoded reply uses the same record producer.

#![forbid(unsafe_code)]
#![deny(unreachable_pub)]

mod assembly;
mod bound_names;
mod collect;
mod collected;
mod collection;
mod concerns;
mod config;
mod direct_calls;
mod discover;
mod export_names;
mod glob;
mod http_get;
mod immutable_calls;
mod import_bindings;
mod installed;
mod jsdoc;
mod kept;
mod kinds;
mod layer;
mod manifest;
mod options;
mod options_target;
mod outside_dynamic;
mod outside_forms;
mod outside_names;
mod outside_page;
mod page_loads;
mod parse;
mod places;
mod pytext;
mod records;
mod references;
mod resolve;
mod resolver;
mod scan;
mod source;
mod source_input;
mod symbols;
mod symbols_ast;
mod symbols_emit;
mod symbols_members;
mod symbols_reexports;
mod symbols_signature;
mod symbols_types;
mod syntax;
mod test_callbacks;
mod test_sources;
mod tree;
mod unselected;

use archkeel_facts::envelope::{test_features, Provenance, Reply};
use archkeel_facts::protocol::Version;
use archkeel_facts::request::TypeScriptRequest;

pub use crate::collect::reply;

/// Test features read planted faults, so the core refuses a build with one (AD-406).
pub const TEST_FEATURES: &[&str] = test_features(false);

/// The provenance of this build: the collector of its profile with the code digest of the workspace.
pub fn provenance() -> Provenance {
    archkeel_facts::native_provenance!(TypeScript)
}

/// Whether this path identifies a TypeScript test source candidate.
pub fn is_test_source(path: &str) -> bool {
    use source_input::{classify_file, SourceKind};
    matches!(
        classify_file(path).and_then(|suffix| suffix.source_kind()),
        Some(SourceKind::TypeScript)
    ) && test_sources::is_test_source(path)
}

/// The typed reply of one request: the same facts that `reply` writes as compressed bytes.
pub fn typed_reply(
    request: &TypeScriptRequest,
    provenance: Provenance,
    version: Version,
) -> Result<Reply, String> {
    let (facts, pending) = collect::gather(request, provenance, true);
    let reply = records::typed_reply(version, facts, &pending);
    drop(pending);
    reply
}
