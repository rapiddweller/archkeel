// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn every_table_name_has_one_class() {
    let mut names = BTreeSet::new();
    let mut macros = 0;
    let mut inert = 0;
    for (kind, group) in BUILTINS {
        for name in group.split_whitespace() {
            assert!(names.insert(name), "{name}");
            macros += usize::from(matches!(kind, Kind::Prelude | Kind::Derive));
            inert += usize::from(*kind == Kind::Inert);
        }
    }
    assert_eq!((macros, inert, names.len()), (8, 46, 57));
}
