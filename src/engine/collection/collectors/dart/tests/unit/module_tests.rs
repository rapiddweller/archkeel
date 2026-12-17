// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::dart_module_name;

// The expected values come from `ir.facts.dart_module_name`.
#[test]
fn a_path_gives_the_python_module_name() {
    let name = |path| dart_module_name(path);
    assert_eq!(name("lib/src/a.dart").as_deref(), Some("lib.src.a"));
    assert_eq!(name("lib/a-b.g.dart").as_deref(), Some("lib.a_b_g"));
    assert_eq!(name("my-pkg/a.dart").as_deref(), Some("my_pkg.a"));
    assert_eq!(name("lib/9a.dart"), None);
    assert_eq!(name(".dart"), None);
    assert_eq!(name("lib/é.dart"), None);
    assert_eq!(name("_x/.hidden.dart").as_deref(), Some("_x._hidden"));
}
