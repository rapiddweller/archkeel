// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Writes the fact records of compact gaps.

use std::collections::BTreeSet;

use archkeel_facts::data::GapData;
use archkeel_facts::ids::{EvidenceId, ModuleName};
use archkeel_facts::vocab::ResolutionDimension;
use archkeel_facts::{GapFact, Record};

/// Compact pair-gap entry materialized into `Record<GapFact>` at finish (#1942).
pub(super) struct CompactPairGap {
    pub(super) source: u32,
    pub(super) target: u32,
    pub(super) reason: u32,
    pub(super) evidence: u32,
    pub(super) other_calls: BTreeSet<u32>,
    pub(super) dispatch: bool,
    pub(super) runtime_effects: bool,
    pub(super) no_name_route: bool,
}

impl CompactPairGap {
    pub(super) fn to_record(&self, strings: &[String]) -> Record<GapFact> {
        let source = pool_str(strings, self.source);
        let reason = pool_str(strings, self.reason);
        let evidence = pool_str(strings, self.evidence);
        let mut data = GapData::at(reason, pool_str(strings, self.target));
        data.source_module = Some(ModuleName::new(source));
        data.dispatch = self.dispatch;
        data.no_name_route = self.no_name_route;
        data.resolution_dimension = self
            .runtime_effects
            .then_some(ResolutionDimension::RuntimeEffects);
        let mut record =
            Record::unknown_gap(reason, Some(evidence), source, GapFact::CollectionGap(data)).1;
        record.evidence_ids.extend(
            self.other_calls
                .iter()
                .map(|&id| EvidenceId::new(pool_str(strings, id))),
        );
        record
    }
}

fn pool_str(strings: &[String], id: u32) -> &str {
    usize::try_from(id)
        .ok()
        .and_then(|s| strings.get(s))
        .map_or("", String::as_str)
}
