// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn the_first_part_names_the_namespace_of_a_module() {
    assert_eq!(first_part("shop.a"), "shop");
    assert_eq!(first_part("shop"), "shop");
}
