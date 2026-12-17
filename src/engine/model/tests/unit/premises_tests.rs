// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn report_words_keep_the_review_kind_distinct_from_declarations() {
    for (kind, word) in [
        (PremiseKind::TrojanHorseReach, "trojan_horse_reach"),
        (PremiseKind::ExternalUser, "external_user"),
        (PremiseKind::ApprovedWindow, "approved_window"),
        (
            PremiseKind::Declared(PremiseName::StandardLibraryUnchanged),
            "standard_library_unchanged",
        ),
        (
            PremiseKind::Declared(PremiseName::UserCodeOutsideProduct),
            "user_code_outside_product",
        ),
        (
            PremiseKind::Declared(PremiseName::StaticPagesServedFromTheirDirectory),
            "static_pages_served_from_their_directory",
        ),
    ] {
        assert_eq!(kind_word(kind), word);
    }
}
