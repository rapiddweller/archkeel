// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Visit typed records by section during admission (AD-346).

use archkeel_facts::{FactData, Record, Section};

/// A typed visitor of the records of one section.
pub(crate) trait Visitor {
    fn record<D: FactData>(&mut self, section: &Section, record: &Record<D>) -> Result<(), String>;
}

fn each<D: FactData, V: Visitor>(
    section: &Section,
    records: &[Record<D>],
    visitor: &mut V,
) -> Result<(), String> {
    records
        .iter()
        .try_for_each(|record| visitor.record(section, record))
}

/// Give the records in `start..end` to the visitor.
pub(crate) fn visit<V: Visitor>(
    section: &Section,
    start: usize,
    end: usize,
    visitor: &mut V,
) -> Result<(), String> {
    let range = start..end;
    match section {
        Section::Imports(records) => each(section, &records[range], visitor),
        Section::Symbols(records) => each(section, &records[range], visitor),
        Section::Calls(records) => each(section, &records[range], visitor),
        Section::References(records) => each(section, &records[range], visitor),
        Section::Bindings(records) => each(section, &records[range], visitor),
        Section::Constructs(records) => each(section, &records[range], visitor),
        Section::TypingSignals(records) => each(section, &records[range], visitor),
        Section::Unknowns(records) => each(section, &records[range], visitor),
    }
}
