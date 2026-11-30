// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Writes the fact records of compact gaps.

use std::collections::BTreeSet;

use archkeel_facts::data::{DispatchHold, GapData};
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
    pub(super) implementation_evidence: bool,
    pub(super) dispatch: bool,
    pub(super) runtime_effects: bool,
    pub(super) no_name_route: bool,
    pub(super) rust_dispatch: Option<Box<DispatchHold>>,
}

impl CompactPairGap {
    pub(super) fn to_record(&self, strings: &[String]) -> Record<GapFact> {
        let dimension = self
            .runtime_effects
            .then_some(ResolutionDimension::RuntimeEffects);
        let mut record = compact_gap_record(
            strings,
            (self.source, self.target, self.reason, self.evidence),
            (self.dispatch, dimension, self.no_name_route, false),
            self.rust_dispatch.clone(),
        );
        record.evidence_ids.extend(
            self.other_calls
                .iter()
                .map(|&id| EvidenceId::new(pool_str(strings, id))),
        );
        record
    }
}

/// Compact named-site gap streamed into the reply without bulk `Record` allocation (#1942).
pub(super) struct CompactNamedSite {
    pub(super) source: u32,
    pub(super) target: u32,
    pub(super) reason: u32,
    pub(super) evidence: u32,
    pub(super) no_name_route: bool,
}

impl CompactNamedSite {
    pub(super) fn to_record(&self, strings: &[String]) -> Record<GapFact> {
        compact_gap_record(
            strings,
            (self.source, self.target, self.reason, self.evidence),
            (
                false,
                Some(ResolutionDimension::Imports),
                self.no_name_route,
                true,
            ),
            None,
        )
    }
}

/// Sort key matching `UNKNOWN-<16 hex>` lexicographical order without holding all `Record`s.
pub(super) fn unknown_id_key(reason: &str, evidence: &str, source: &str) -> u64 {
    let (id, _) = Record::unknown_gap(reason, Some(evidence), source, GapFact::collection("", ""));
    u64::from_str_radix(id.strip_prefix("UNKNOWN-").unwrap_or(""), 16).unwrap_or(0)
}

fn compact_gap_record(
    strings: &[String],
    (source, target, reason, evidence): (u32, u32, u32, u32),
    (dispatch, resolution_dimension, no_name_route, source_resolution): (
        bool,
        Option<ResolutionDimension>,
        bool,
        bool,
    ),
    rust_dispatch: Option<Box<DispatchHold>>,
) -> Record<GapFact> {
    let source = pool_str(strings, source);
    let target = pool_str(strings, target);
    let reason = pool_str(strings, reason);
    let evidence = pool_str(strings, evidence);
    let mut data = GapData::at(reason, target);
    data.source_module = Some(ModuleName::new(source));
    data.dispatch = dispatch;
    data.no_name_route = no_name_route;
    data.resolution_dimension = resolution_dimension;
    data.rust_dispatch = rust_dispatch;
    let fact = if source_resolution {
        GapFact::SourceResolutionGap(data)
    } else {
        GapFact::CollectionGap(data)
    };
    Record::unknown_gap(reason, Some(evidence), source, fact).1
}

pub(super) fn pool_str(strings: &[String], id: u32) -> &str {
    usize::try_from(id)
        .ok()
        .and_then(|s| strings.get(s))
        .map_or("", String::as_str)
}
