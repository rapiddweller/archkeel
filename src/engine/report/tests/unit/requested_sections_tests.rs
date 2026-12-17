// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::Section;

#[test]
fn each_section_name_selects_only_that_section() {
    for &section in Section::ALL {
        assert_eq!(Section::of_name(section.name()), Some(section));
    }
    assert_eq!(Section::of_name("transitive_paths"), None);
}
