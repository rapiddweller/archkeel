// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The facts of one collection, before the producer of the reply writes the records of the
//! sections that come after the imports (`records::plan`), and the lists of records that the
//! tests and the dump read.

use archkeel_facts::envelope::{Evidence, ExcludedSource, FileFact, Input, Provenance, Target};
use archkeel_facts::{GapFact, ImportFact, IntoSection, Record, Section};
use serde_json::Value;

/// The facts of one collection, in the order the reply writes them.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Facts {
    pub provenance: Provenance,
    pub git_head: String,
    pub dirty: Value,
    pub scope: Vec<String>,
    pub sections: Vec<Section>,
    pub features: Vec<&'static str>,
    /// The construct capabilities: `(name, status)`, for example `("string_literal_compare", "partial")`.
    pub constructs: Vec<(&'static str, &'static str)>,
    pub inputs: Vec<Input>,
    pub files: Vec<FileFact>,
    /// The resolved target of each import record, in the order of the walk.
    pub imports: Vec<Target>,
    pub selected_files: Vec<String>,
    pub excluded_sources: Vec<ExcludedSource>,
    pub files_read: usize,
    /// Coverage gaps. The collection is complete only when there is none.
    pub gaps: Vec<Record<GapFact>>,
    pub page_loads: Vec<archkeel_facts::page_load::PageLoad>,
    pub http_gets: Vec<archkeel_facts::envelope::HttpGet>,
    pub evidence: Vec<Evidence>,
}

/// An import record of archkeel-facts (AD-345).
pub(crate) type ImportRecord = Record<ImportFact>;

/// The records of this phase: the import records and their targets.
#[derive(Default)]
pub(crate) struct Records {
    /// All import records, sorted by id: a statement with bound names is replaced by one record for
    /// each name.
    pub imports: Vec<ImportRecord>,
    /// The targets in the order of the walk, with the expanded statements in place.
    pub targets: Vec<Target>,
}

/// The typed import records of the facts.
pub(crate) fn import_section(facts: &Facts) -> &[ImportRecord] {
    facts
        .sections
        .iter()
        .find_map(ImportFact::records)
        .unwrap_or_default()
}
