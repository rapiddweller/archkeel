// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::typescript::ModeState;
use super::*;

#[test]
fn typescript_requires_inventory_only_for_the_index() {
    use archkeel_typescript_collector::Mode;

    for automatic in [false, true] {
        assert_eq!(ModeState::Exports.inputs(automatic), (Mode::Exports, None));
        for listing in ["", "src/a.ts\0"] {
            let index = ModeState::Index(listing.to_owned());
            assert_eq!(index.inputs(automatic), (Mode::CodeIndex, Some(listing)));
        }
    }
    assert_eq!(
        ModeState::Verification.inputs(true),
        (Mode::Discovery, None)
    );
    assert_eq!(
        ModeState::Verification.inputs(false),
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

#[test]
fn an_explicit_source_must_still_match_the_file_before_publication() {
    use crate::tests::{commit, identity, scan};
    use std::fs;

    let dir = crate::repository::tests::scratch("bind-syntax");
    fs::create_dir(dir.join("src")).unwrap();
    let file = dir.join("src/Order.java");
    fs::write(&file, "class Order {}").unwrap();
    fs::write(dir.join(".archkeel.json"), "{}").unwrap();
    fs::write(
        dir.join("archkeel.toml"),
        "[scan]\nlanguage='java'\nroots=['src']\nnamespace='shop'\n",
    )
    .unwrap();
    commit(&dir);
    let result = scan(&identity(dir.to_str().unwrap()), 1 << 20).unwrap();
    fs::write(file, "class Changed {}").unwrap();
    let error = bind(result.profile, &result.root, result.reply.reply()).unwrap_err();
    assert!(error
        .reason
        .contains("src/Order.java differs from its digest"));
}
