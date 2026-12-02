// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The native TypeScript collector of Archkeel as a library (AD-406).
//!
//! Two callers run one collection: the binary `archkeel-typescript-collector` (`main.rs`), which
//! the public channel starts for a compressed reply (`reply`). The same binary also serves the
//! installed core on a private channel (`typed_reply`). Both use the same record producer
//! (`records::plan`); only the sink differs.

#![forbid(unsafe_code)]
#![deny(unreachable_pub)]

mod bound_names;
mod collect;
mod collected;
mod collection;
mod concerns;
mod config;
mod discover;
mod export_names;
mod glob;
mod import_bindings;
mod installed;
mod jsdoc;
mod kept;
mod kinds;
mod layer;
mod manifest;
mod options;
mod options_target;
mod outside_forms;
mod outside_names;
mod outside_page;
mod outside_scripts;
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
mod syntax;
mod test_sources;
mod tree;
mod unselected;

use archkeel_facts::envelope::{test_features, Provenance, Reply};
use archkeel_facts::request::TypeScriptRequest;
use archkeel_wire::protocol::Version;

pub use crate::collect::reply;

/// Test features read planted faults, so the private worker refuses a build with one (AD-406).
pub const TEST_FEATURES: &[&str] = test_features(false);

/// The provenance of this build: the collector of its profile with the code digest of the workspace.
pub fn provenance() -> Provenance {
    archkeel_facts::native_provenance!(TypeScript)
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
