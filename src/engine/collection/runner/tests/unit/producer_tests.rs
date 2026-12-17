// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn missing_producer_windows_never_yields_complete() {
    for (incomplete_windows, unread_source) in
        [(false, false), (true, false), (false, true), (true, true)]
    {
        assert_eq!(
            windows_state(None, incomplete_windows, unread_source),
            CollectionState::Partial
        );
    }
}

#[test]
fn explicit_complete_requires_clean_windows_and_sources() {
    assert_eq!(
        windows_state(Some(CollectionState::Complete), false, false),
        CollectionState::Complete
    );
    assert_eq!(
        windows_state(Some(CollectionState::Complete), true, false),
        CollectionState::Partial
    );
    assert_eq!(
        windows_state(Some(CollectionState::Complete), false, true),
        CollectionState::Partial
    );
    for preserved in [
        CollectionState::NotRequested,
        CollectionState::Unsupported,
        CollectionState::Partial,
    ] {
        assert_eq!(windows_state(Some(preserved), false, false), preserved);
    }
}
