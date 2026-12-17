// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn the_first_part_names_the_package() {
    assert_eq!(first_part("os.path"), "os");
    assert_eq!(first_part("app"), "app");
}
