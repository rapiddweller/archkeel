// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Writes the fact records of compact gaps.

use archkeel_facts::data::GapData;
use archkeel_facts::ids::ModuleName;
use archkeel_facts::{GapFact, Record};

/// Compact pair-gap entry materialized into `Record<GapFact>` at finish (#1942).
pub(super) struct CompactPairGap {
    pub(super) source: u32,
    pub(super) target: u32,
    pub(super) reason: u32,
    pub(super) evidence: u32,
}

impl CompactPairGap {
    pub(super) fn to_record(&self, strings: &[String]) -> Record<GapFact> {
        let source = pool_str(strings, self.source);
        let reason = pool_str(strings, self.reason);
        let evidence = pool_str(strings, self.evidence);
        let mut data = GapData::at(reason, pool_str(strings, self.target));
        data.source_module = Some(ModuleName::new(source));
        Record::unknown_gap(reason, Some(evidence), source, GapFact::CollectionGap(data)).1
    }
}

fn pool_str(strings: &[String], id: u32) -> &str {
    usize::try_from(id)
        .ok()
        .and_then(|s| strings.get(s))
        .map_or("", String::as_str)
}

#[test]
fn compact_gaps_keep_distinct_sites_and_the_source_as_subject() {
    let mut builder = super::Builder::default();
    let cases = [
        ("unread", "E1", "app", "lib"),
        ("unread", "E2", "app", ""),
        ("unread", "E1", "other", "lib"),
        ("ambiguous", "E1", "app", "lib"),
    ];
    for (reason, site, source, target) in cases {
        builder.pair_gap(reason, site, source, target);
        builder.pair_gap(reason, site, source, target);
    }
    let gaps = builder.take_gaps();
    assert_eq!(gaps.len(), cases.len());
    for (reason, site, source, target) in cases {
        let mut data = GapData::at(reason, target);
        data.source_module = Some(ModuleName::new(source));
        let (_, expected) =
            Record::unknown_gap(reason, Some(site), source, GapFact::CollectionGap(data));
        assert!(gaps.contains(&expected));
    }
}
