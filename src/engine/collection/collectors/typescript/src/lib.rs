// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Translate one TypeScript compiler program into a measured ArchKeel reply.

#![forbid(unsafe_code)]
#![deny(unreachable_pub)]

mod assembly;
mod collect;
mod compiler;
pub use compiler::Mode;
mod http_get;
mod imports;
mod outside_page;
mod page_documents;
mod page_loads;
mod records;
mod runtime;
mod test_sources;

use std::io::Write;

use archkeel_facts::Section;
use archkeel_facts::envelope::CollectorFailure;
use archkeel_facts::envelope::{LimitSupport, ProfileLimits, Provenance, Reply, test_features};
use archkeel_facts::protocol::Version;
use archkeel_facts::request::TypeScriptRequest;

/// Test features read planted faults, so the core refuses a build with one (AD-406).
pub const TEST_FEATURES: &[&str] = test_features(false);

/// The provenance of this build: the collector of its profile with the code digest of the workspace.
pub fn provenance() -> Provenance {
    archkeel_facts::native_provenance!(TypeScript)
}

/// Syntax only: no program is checked and nothing is resolved. The path gives the script kind.
pub fn written_callers(
    path: &str,
    text: &str,
    name: &str,
) -> Result<compiler::callers::Callers, String> {
    compiler::callers::written(path, text, name)
}

/// Git supplies test candidates. The compiler selects supported sources.
pub fn is_test_source(path: &str) -> bool {
    test_sources::is_test_source(path)
        && path.rsplit_once('.').is_some_and(|(stem, suffix)| {
            collect::source_suffix(suffix) && !(stem.ends_with(".d") && suffix.ends_with("ts"))
        })
}

/// Write the import and coverage sections for the external wire oracle.
pub fn reply(
    request: &TypeScriptRequest,
    provenance: Provenance,
    version: Version,
    out: impl Write,
) -> Result<(), String> {
    let collected = collect::gather(request, provenance, Mode::Verification, None)
        .map_err(|why| why.to_string())?;
    archkeel_wire::stream::encode_stream(version, collected.head, out, |sink| {
        collected.plan.write(sink)
    })
}

/// Admit declarations and imports from the same run and the same measured source bytes.
pub fn typed_reply(
    request: &TypeScriptRequest,
    provenance: Provenance,
    version: Version,
    mode: Mode,
    inventory: Option<&str>,
) -> Result<Reply, CollectorFailure> {
    if request.resolver.test_sources.is_some() != inventory.is_some()
        || (mode == Mode::CodeIndex) != inventory.is_some()
    {
        return Err("missing TypeScript compiler inventory".to_owned().into());
    }
    let collected = collect::gather(request, provenance, mode, inventory)?;
    let mut reply =
        archkeel_wire::typed::assemble(version, collected.head, |sink| collected.plan.write(sink))?;
    reply.facts.excluded_sources = collected.excluded;
    reply.facts.scope_premise = Some(records::premise(collected.bundler).to_owned());
    reply.facts.profile_limits = Some(ProfileLimits {
        dependency_symbols: LimitSupport::Unsupported,
        interface_boundary: LimitSupport::Supported,
        publication_surface: LimitSupport::Supported,
    });
    collected
        .declarations
        .admit(&mut reply, collected.sources, mode == Mode::CodeIndex)?;
    collected.pages.record(&mut reply);
    let facts = &mut reply.facts;
    if let Some(symbols) = facts.sections.iter().find_map(|section| match section {
        Section::Symbols(rows) => Some(rows.as_slice()),
        _ => None,
    }) {
        for (module, runtime) in collected.runtime {
            http_get::record(
                &runtime.http_gets,
                &module,
                symbols,
                &mut facts.evidence,
                &mut facts.http_gets,
            );
        }
    }
    facts.evidence.sort_by(|a, b| a.id.cmp(&b.id));
    facts.evidence.dedup_by(|a, b| a.id == b.id);
    Ok(reply)
}

#[cfg(test)]
#[path = "../tests/unit/assembly_identity_tests.rs"]
mod assembly_identity_tests;
#[cfg(test)]
#[path = "../tests/unit/assembly_tests.rs"]
mod assembly_tests;
#[cfg(test)]
#[path = "../tests/unit/bound_names_tests.rs"]
mod bound_names_tests;
#[cfg(test)]
#[path = "../tests/unit/limitations_tests.rs"]
mod limitations_tests;
