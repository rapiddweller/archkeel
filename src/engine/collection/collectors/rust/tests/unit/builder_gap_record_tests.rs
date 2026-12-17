// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn compact_gaps_keep_distinct_sites_and_the_source_as_subject() {
    let mut builder = super::super::Builder::default();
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
