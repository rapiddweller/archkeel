// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn an_observed_pair_can_be_excluded_only_with_proven_users() {
    let pair = ("app", "api");
    let other = ("other", "api");

    let unproven = PairReads(None);
    assert!(unproven.reads(true, true, pair));
    assert!(unproven.reads(true, false, pair));

    let dispatch_only = PairReads(Some(HashSet::new()));
    assert!(!dispatch_only.reads(true, true, pair));
    assert!(dispatch_only.reads(true, false, pair));
    assert!(dispatch_only.reads(false, true, pair));

    let selected = PairReads(Some(HashSet::from([pair])));
    assert!(!selected.reads(true, false, pair));
    assert!(selected.reads(false, false, pair));
    assert!(selected.reads(true, false, other));
}
