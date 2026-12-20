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

#[test]
fn typescript_requires_inventory_only_for_the_index() {
    use archkeel_typescript_collector::Mode;

    for automatic in [false, true] {
        assert_eq!(TypeScript::Exports.inputs(automatic), (Mode::Exports, None));
        for listing in ["", "src/a.ts\0"] {
            let index = TypeScript::Index(listing.to_owned());
            assert_eq!(index.inputs(automatic), (Mode::CodeIndex, Some(listing)));
        }
    }
    assert_eq!(
        TypeScript::Verification.inputs(true),
        (Mode::Discovery, None)
    );
    assert_eq!(
        TypeScript::Verification.inputs(false),
        (Mode::Verification, None)
    );
}

#[test]
fn a_linked_reply_cannot_select_another_profiles_checks() {
    for &expected in Profile::ALL {
        for &actual in Profile::ALL {
            assert_eq!(ensure_profile(expected, actual).is_ok(), expected == actual);
        }
    }
}
