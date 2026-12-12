// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The reply of the collector: the import records, expanded to one record for each bound name
//! (`_named_imports`), and the gaps. TypeScript is supported at import level only in 5.0, so the
//! typed code index also carries bounded call witnesses.

use std::io::{self, Write};

use archkeel_facts::envelope::validation::{InterfaceNeed, Registered};
use archkeel_facts::envelope::{Profile, SectionName, Validation};
use archkeel_facts::protocol::Version;
use archkeel_facts::{GapFact, ImportFact, IntoSection, Record, Section, SymbolFact};
use archkeel_wire::stream::{encode_stream, Head, SectionSink, Tail};

use crate::bound_names::expand;
use crate::collected::{Facts, Records};
use crate::kept::Pending;

/// The import features that the registered set of the collector states.
const NATIVE_IMPORTS: [&str; 4] = [
    "literal-imports",
    "relative-specifiers",
    "node-builtins",
    "local-runtime-closure",
];

/// The static premise for the active resolver settings (AD-788, AD-876).
fn premise(pending: &Pending) -> &'static str {
    if pending.bundler {
        "the bundler's aliases match tsconfig paths"
    } else {
        "the TSConfig module settings are those of the runtime"
    }
}

/// The validation table of the collector (AD-688): the sections `imports` and `unknowns` with the
/// four native import features, and optionally `bundler-mode-v1`. An interface statement needs
/// no feature; the standard library is empty.
pub(crate) fn validation() -> Validation {
    use SectionName::{Calls, Imports, Symbols, Unknowns};
    Validation {
        // AD-3420: the declarations of the project compiler are an optional section of the reply.
        registered: vec![Registered::of(&[Imports, Unknowns], &NATIVE_IMPORTS)
            .with_optional_sections(&[Symbols, Calls])
            .with_optional_features(&["bundler-mode-v1"])],
        interface: InterfaceNeed::Nothing,
        standard_library: Profile::TypeScript.as_str().to_owned(),
    }
}

/// What the producer holds before the first record is written.
pub(crate) struct Plan {
    expanded: Records,
    symbols: Vec<Record<SymbolFact>>,
    gaps: Vec<Record<GapFact>>,
    selected_files: Vec<String>,
    files_read: usize,
    evidence: Vec<archkeel_facts::envelope::Evidence>,
}

/// The one producer of the reply: the head, and the plan whose `write` gives each section to a
/// sink. The stream of the reply and the lists of the tests both run this code.
pub(crate) fn plan(mut facts: Facts, pending: &Pending) -> (Head, Plan) {
    let mut expanded = Records::default();
    expand(&facts, pending, &mut expanded);
    expanded
        .imports
        .sort_by(|left, right| left.id.cmp(&right.id));
    let symbols = std::mem::take(&mut facts.sections)
        .into_iter()
        .find_map(|section| match section {
            Section::Symbols(records) => Some(records),
            _ => None,
        })
        .unwrap_or_default();
    let head = Head {
        provenance: facts.provenance.clone(),
        git_head: facts.git_head.clone(),
        dirty: facts.dirty.clone(),
        scope: std::mem::take(&mut facts.scope),
        sections: vec![
            ImportFact::section_name(),
            SymbolFact::section_name(),
            GapFact::section_name(),
        ],
        features: std::mem::take(&mut facts.features),
        constructs: Vec::new(),
        inputs: std::mem::take(&mut facts.inputs),
        source_digest: None,
        files: std::mem::take(&mut facts.files),
        imports: std::mem::take(&mut expanded.targets),
        validation: validation(),
    };
    let plan = Plan {
        expanded,
        symbols,
        gaps: std::mem::take(&mut facts.gaps),
        selected_files: std::mem::take(&mut facts.selected_files),
        files_read: facts.files_read,
        evidence: std::mem::take(&mut facts.evidence),
    };
    (head, plan)
}

impl Plan {
    /// Write the sections in the order of the capability.
    pub(crate) fn write(self, sink: &mut impl SectionSink) -> io::Result<Tail> {
        let Self {
            expanded,
            symbols,
            gaps,
            selected_files,
            files_read,
            evidence,
        } = self;
        sink.write_typed_section::<ImportFact>(|out| out.write_all(&expanded.imports))?;
        sink.write_typed_section::<SymbolFact>(|out| out.write_all(&symbols))?;
        sink.write_typed_section::<GapFact>(|out| out.write_all(&gaps))?;
        Ok(Tail {
            measures: None,
            selected_files,
            files_read,
            gaps,
            evidence,
        })
    }
}

/// The reply of the facts of a request, written into `out` (a compressed 8.0.0 or 9.0.0 reply).
pub(crate) fn write_reply(
    version: Version,
    facts: Facts,
    pending: &Pending,
    out: impl Write,
) -> Result<(), String> {
    let (head, plan) = plan(facts, pending);
    encode_stream(version, head, out, |writer| plan.write(writer))
}

/// The typed reply of the facts of a request (AD-406): the same plan and the same sections as
/// `write_reply`, given to the typed sink of the wire instead of the compressor.
pub(crate) fn typed_reply(
    version: Version,
    mut facts: Facts,
    pending: &Pending,
) -> Result<archkeel_facts::envelope::Reply, String> {
    use archkeel_facts::envelope::{LimitSupport, ProfileLimits};
    let excluded_sources = std::mem::take(&mut facts.excluded_sources);
    let page_loads = std::mem::take(&mut facts.page_loads);
    let http_gets = std::mem::take(&mut facts.http_gets);
    let (head, mut plan) = plan(facts, pending);
    let calls = pending.code_index.then(|| {
        crate::direct_calls::finish(
            &head.files,
            &plan.symbols,
            |path| pending.kept.get(path)?.direct_calls.as_ref(),
            &head.imports,
            &plan.expanded.imports,
            &mut plan.evidence,
        )
    });
    let mut reply = archkeel_wire::typed::assemble(version, head, |sink| plan.write(sink))?;
    if let Some((records, witnesses)) = calls {
        reply.facts.sections.push(Section::Calls(records));
        reply.facts.capabilities.sections.push(SectionName::Calls);
        reply.facts.direct_calls = Some(witnesses);
    }
    reply.facts.excluded_sources = excluded_sources;
    reply.facts.page_loads = Some(page_loads);
    reply.facts.http_gets = http_gets;
    reply.facts.scope_premise = Some(premise(pending).to_owned());
    reply.facts.profile_limits = Some(ProfileLimits {
        dependency_symbols: LimitSupport::Unsupported,
        interface_boundary: LimitSupport::Supported,
        publication_surface: LimitSupport::Supported,
    });
    Ok(reply)
}
