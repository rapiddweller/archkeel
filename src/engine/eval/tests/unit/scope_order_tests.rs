// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

/// A source is read once for a subject, and a rule and a run share the sources that they both
/// read: `State`, `ProfileLimit`, `ScopedGaps` and `PairGaps`.
#[test]
fn each_order_reads_a_source_once_and_both_read_the_shared_ones() {
    for order in [&RULE_ORDER[..], &RUN_ORDER[..]] {
        for (at, source) in order.iter().enumerate() {
            assert!(!order[at + 1..].contains(source));
        }
    }
    for shared in [
        Source::State,
        Source::ProfileLimit,
        Source::ScopedGaps,
        Source::PairGaps,
    ] {
        assert!(RULE_ORDER.contains(&shared) && RUN_ORDER.contains(&shared));
    }
}

/// The run reads a kept pair gap before a gap that states its effect; a rule reads the effect
/// first, as before the one list. A fact that makes the scope incomplete comes first for both.
#[test]
fn the_orders_keep_the_readings_of_each_subject() {
    let at = |order: &[Source], source| order.iter().position(|s| *s == source).unwrap();
    assert!(at(&RUN_ORDER, Source::PairGaps) < at(&RUN_ORDER, Source::ScopedGaps));
    assert!(at(&RULE_ORDER, Source::ScopedGaps) < at(&RULE_ORDER, Source::PairGaps));
    assert_eq!(RUN_ORDER[0], Source::State);
    assert!(at(&RULE_ORDER, Source::State) < at(&RULE_ORDER, Source::ProfileLimit));
    assert!(at(&RULE_ORDER, Source::DynamicImport) < at(&RULE_ORDER, Source::Receipt));
}
