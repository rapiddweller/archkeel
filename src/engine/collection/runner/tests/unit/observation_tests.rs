// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;
#[test]
fn explicit_complete_requires_clean_windows_and_sources() {
    assert_eq!(
        windows_state(CollectionState::Complete, false, false),
        CollectionState::Complete
    );
    assert_eq!(
        windows_state(CollectionState::Complete, true, false),
        CollectionState::Partial
    );
    assert_eq!(
        windows_state(CollectionState::Complete, false, true),
        CollectionState::Partial
    );
    for preserved in [
        CollectionState::NotRequested,
        CollectionState::Unsupported,
        CollectionState::Partial,
    ] {
        assert_eq!(windows_state(preserved, false, false), preserved);
    }
}
