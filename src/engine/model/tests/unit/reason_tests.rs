// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn a_count_of_one_has_the_singular_form() {
    let text = |reason: Reason| reason.to_string();
    let gaps = |whole, reported| Reason::Incomplete(Incomplete::CoverageGaps { whole, reported });
    assert_eq!(
        text(gaps(1, 1)),
        "incomplete scope: the collector reports 1 coverage gap"
    );
    assert_eq!(
        text(gaps(2, 2)),
        "incomplete scope: the collector reports 2 coverage gaps"
    );
    // The line counts each gap that the report lists, and names the gaps of the whole scope.
    assert_eq!(
        text(gaps(3, 4)),
        "incomplete scope: the collector reports 4 coverage gaps; 3 of them leave the whole \
             scope unknown"
    );
    assert_eq!(
        text(gaps(1, 2)),
        "incomplete scope: the collector reports 2 coverage gaps; 1 of them leaves the whole \
             scope unknown"
    );
    assert_eq!(
        text(Reason::Incomplete(Incomplete::UnknownImports(1))),
        "incomplete scope: 1 import is not resolved and no gap names it"
    );
    assert_eq!(
        text(Reason::Incomplete(Incomplete::UnknownImports(3))),
        "incomplete scope: 3 imports are not resolved and no gap names them"
    );
}
