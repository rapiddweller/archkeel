// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::{distinct_modules, JoinRefusal};

#[test]
fn modules_of_different_names_are_distinct() {
    assert_eq!(distinct_modules(&[vec!["a.x"], vec!["b.y"]]), Ok(()));
}

#[test]
fn a_module_held_by_two_parts_is_refused_by_name() {
    assert_eq!(
        distinct_modules(&[vec!["a.x", "s.t"], vec!["b.y", "s.t"]]),
        Err(JoinRefusal::DuplicateModule {
            module: "s.t".to_owned(),
            parts: [0, 1]
        })
    );
}

#[test]
fn a_module_repeated_inside_one_part_is_not_a_duplicate_of_another_part() {
    assert_eq!(distinct_modules(&[vec!["a.x", "a.x"], vec!["b.y"]]), Ok(()));
}
