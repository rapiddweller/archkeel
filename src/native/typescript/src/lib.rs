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
mod discover;
mod export_names;
mod glob;
mod http_get;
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
mod syntax;
mod test_sources;
mod tree;
mod unselected;

use archkeel_facts::envelope::{test_features, Provenance, Reply};
use archkeel_facts::protocol::Version;
use archkeel_facts::request::TypeScriptRequest;

pub use crate::collect::reply;
use crate::http_get::HttpGetObservation;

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

/// The typed import reply with declarations admitted by the linked compiler provider.
pub fn typed_reply(
    request: &TypeScriptRequest,
    provenance: Provenance,
    version: Version,
    augment: impl FnOnce(&mut Reply) -> Result<(), String>,
) -> Result<Reply, String> {
    let (facts, pending) = collect::gather(request, provenance, true);
    let (mut reply, http_gets) = records::typed_reply(version, facts, &pending)?;
    drop(pending);
    augment(&mut reply)?;
    if !http_gets.is_empty() {
        let symbols = reply
            .facts
            .sections
            .iter()
            .find_map(|section| match section {
                archkeel_facts::Section::Symbols(rows) => Some(rows.as_slice()),
                _ => None,
            });
        if let Some(symbols) = symbols {
            reply.facts.http_gets = http_get::bind_http_gets(http_gets, symbols);
        }
    }
    Ok(reply)
}
