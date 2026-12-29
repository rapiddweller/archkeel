// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The same import and coverage records feed the wire oracle and the typed reply.

use archkeel_facts::envelope::validation::{InterfaceNeed, Registered};
use archkeel_facts::envelope::{Evidence, Profile, ResolutionFeature, SectionName, Validation};
use archkeel_facts::{GapFact, ImportFact, Record};
use archkeel_wire::stream::{SectionSink, Tail};
use serde::Serialize;
use std::io;

/// Convert a 1-based UTF-16 column (from `site_range`) to a UTF-8 byte offset on `line`.
pub(crate) fn utf16_col_to_byte(line: &str, utf16_col: i64) -> usize {
    let target = usize::try_from(utf16_col.saturating_sub(1)).unwrap_or(0);
    let mut units = 0;
    for (idx, ch) in line.char_indices() {
        if units >= target {
            return idx;
        }
        units += ch.len_utf16();
    }
    line.len()
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize)]
pub(crate) struct Place {
    pub(crate) file: String,
    pub(crate) line: i64,
    pub(crate) column: i64,
    pub(crate) end_line: i64,
    pub(crate) excerpt: String,
}

impl Place {
    pub(crate) fn evidence(&self) -> Evidence {
        Evidence::at(
            &self.file,
            self.line,
            self.end_line,
            self.column,
            &self.excerpt,
        )
    }
}

/// The import features that the registered set of the collector states.
pub(crate) fn native_imports() -> [&'static str; 4] {
    [
        ResolutionFeature::LiteralImports,
        ResolutionFeature::RelativeSpecifiers,
        ResolutionFeature::NodeBuiltins,
        ResolutionFeature::LocalRuntimeClosure,
    ]
    .map(ResolutionFeature::as_str)
}

/// The static premise for the active resolver settings (AD-788, AD-876).
pub(crate) fn premise(bundler: bool) -> &'static str {
    if bundler {
        "the bundler's aliases match tsconfig paths"
    } else {
        "the TSConfig module settings are those of the runtime"
    }
}

/// The validation table of the collector (AD-688): the sections `imports` and `unknowns` with the
/// four native import features, and optionally the bundler mode feature. An interface statement
/// needs no feature; the standard library is empty.
pub(crate) fn validation() -> Validation {
    use SectionName::{Calls, Imports, Symbols, Unknowns};
    Validation {
        // AD-3420: the declarations of the project compiler are an optional section of the reply.
        registered: vec![
            Registered::of(&[Imports, Unknowns], &native_imports())
                .with_optional_sections(&[Symbols, Calls])
                .with_optional_features(&[ResolutionFeature::BundlerMode.as_str()]),
        ],
        interface: InterfaceNeed::Nothing,
        standard_library: Profile::TypeScript.as_str().to_owned(),
    }
}

#[derive(Default)]
pub(crate) struct Plan {
    pub imports: Vec<Record<ImportFact>>,
    pub gaps: Vec<Record<GapFact>>,
    pub selected_files: Vec<String>,
    pub evidence: Vec<Evidence>,
}

impl Plan {
    pub(crate) fn write(mut self, sink: &mut impl SectionSink) -> io::Result<Tail> {
        self.imports.sort_by(|a, b| a.fact_id().cmp(b.fact_id()));
        self.gaps.sort_by(|a, b| a.fact_id().cmp(b.fact_id()));
        self.gaps.dedup_by(|a, b| a.fact_id() == b.fact_id());
        self.evidence.sort_by(|a, b| a.id.cmp(&b.id));
        self.evidence.dedup_by(|a, b| a.id == b.id);
        sink.write_typed_section::<ImportFact>(|out| out.write_all(&self.imports))?;
        sink.write_typed_section::<GapFact>(|out| out.write_all(&self.gaps))?;
        Ok(Tail {
            measures: None,
            files_read: self.selected_files.len(),
            selected_files: self.selected_files,
            gaps: self.gaps,
            evidence: self.evidence,
        })
    }

    pub(crate) fn problem(&mut self, reason: &str) {
        self.gaps
            .push(Record::unknown_gap(reason, None, "", GapFact::collection(reason, "")).1);
    }
}
