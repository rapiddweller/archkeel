// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The request and the typed reply of the survey (AD-454). The reply declares the sections
//! `symbols`, `imports`, `unknowns` and `calls` (AD-796, AD-2883).

use archkeel_facts::envelope::validation::{InterfaceNeed, Registered};
use archkeel_facts::envelope::{
    LimitSupport, OwnedFile, Profile, ProfileLimits, Provenance, Reply, SectionName, Validation,
};
use archkeel_facts::protocol::Version;
use archkeel_facts::request::DartRequest;
use archkeel_facts::{CallFact, GapFact, ImportFact, SymbolFact};
use archkeel_source::ReadScope;
use archkeel_wire::stream::{Head, SectionSink, Tail};

use super::survey;

/// The sections of the survey reply, in their order (AD-796). `calls` is last: a reply without
/// call sites leaves it out (AD-2883).
const SURVEY_SECTIONS: [SectionName; 4] = [
    SectionName::Symbols,
    SectionName::Imports,
    SectionName::Unknowns,
    SectionName::Calls,
];

/// Register the emitted sections without claiming dependency-symbol resolution.
fn validation(sections: &[SectionName]) -> Validation {
    Validation {
        registered: vec![Registered::of(sections, &[])],
        interface: InterfaceNeed::Nothing,
        standard_library: Profile::as_str(Profile::Dart).to_owned(),
    }
}

/// The basis of the resolver (AD-796, #1779): a declaration of a library hides an import of its
/// name, and a project binding through an unprefixed import is the binding, because two
/// non-platform libraries that export one used name are a compile error.
const VALID_PREMISE: &str = "the Dart code is valid (dart analyze accepts it)";

/// Decode a Dart request with the shared wire, as the binary reads it on stdin.
pub fn decode(payload: &[u8]) -> Result<DartRequest, String> {
    archkeel_wire::request::decode_dart(payload)
}

/// The typed reply of one request: explicit symbols, imports and unknowns.
/// `provenance` names the build of the caller. `call_sites` adds the `calls` section: only source
/// navigation reads it, and on a large package it is ten times the rest of the reply (AD-2883).
/// The survey reads only the paths of `scope` (#3013).
pub fn typed_reply(
    request: &DartRequest,
    provenance: Provenance,
    version: Version,
    call_sites: bool,
    scope: ReadScope,
) -> Result<Reply, String> {
    let found = survey(request, call_sites, scope)?;
    let sections = if call_sites {
        &SURVEY_SECTIONS[..]
    } else {
        &SURVEY_SECTIONS[..SURVEY_SECTIONS.len() - 1]
    };
    let parts = found.parts;
    let parsed = found.coverage.files_parsed;
    let full_scope = found.coverage.full_scope;
    let head = Head {
        provenance,
        git_head: request.source.git_head.clone(),
        dirty: serde_json::to_value(&request.source.dirty).map_err(|error| error.to_string())?,
        scope: found.scope,
        sections: sections.iter().copied().map(SectionName::as_str).collect(),
        features: Vec::new(),
        constructs: Vec::new(),
        inputs: found.inputs,
        source_digest: None,
        files: found.files,
        imports: found.targets,
        validation: validation(sections),
    };
    let imports = found.imports;
    let symbols = found.symbols;
    let calls = found.calls;
    let tail = Tail {
        measures: None,
        selected_files: found.coverage.selected_files,
        files_read: usize::try_from(found.coverage.files_read).map_err(|e| e.to_string())?,
        gaps: found.unknowns,
        evidence: found.evidence,
    };
    let mut reply = archkeel_wire::typed::assemble(version, head, |writer| {
        writer.write_typed_section::<SymbolFact>(|out| out.write_all(&symbols))?;
        writer.write_typed_section::<ImportFact>(|out| out.write_all(&imports))?;
        writer.write_typed_section::<GapFact>(|out| out.write_all(&tail.gaps))?;
        if call_sites {
            writer.write_typed_section::<CallFact>(|out| out.write_all(&calls))?;
        }
        Ok(tail)
    })?;
    // AD-749: the survey states the publication surface of each import, so the interface rule
    // decides. It does not state every name that a dependency gives (a directive without `show`
    // binds the whole namespace), so a `target_symbol` or a `through` symbol port stays held.
    // AD-468: each part names its owner.
    reply.facts.profile_limits = Some(ProfileLimits {
        dependency_symbols: LimitSupport::Unsupported,
        interface_boundary: LimitSupport::Supported,
        publication_surface: LimitSupport::Supported,
    });
    reply.facts.scope_premise = Some(VALID_PREMISE.to_owned());
    reply.facts.excluded_sources = found
        .excluded
        .into_iter()
        .map(|path| archkeel_facts::envelope::ExcludedSource { path, module: None })
        .collect();
    // The wire counts a parsed file for each module; a part is a parsed file too (AD-468).
    reply.facts.coverage.files_parsed = parsed;
    reply.facts.coverage.full_scope = full_scope;
    reply.facts.owned_files = parts
        .into_iter()
        .map(|part| OwnedFile {
            rel_path: part.part,
            module: part.part_module,
            owner: part.module,
        })
        .collect();
    Ok(reply)
}
