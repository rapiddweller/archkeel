// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::pinned_names;

#[test]
fn pinned_names_distinguishes_versions_from_absent_owners() {
    assert!(pinned_names("archkeel-python-analyzer@3.12").is_some_and(|n| n.contains(&"os")));
    let older = pinned_names("archkeel-python-analyzer@3.13").unwrap();
    let newer = pinned_names("archkeel-python-analyzer@3.14").unwrap();
    assert!(older.contains(&"os") && newer.contains(&"os"));
    assert!(!older.contains(&"compression"));
    assert!(newer.contains(&"compression"));
    assert!(!older.contains(&"requests") && !newer.contains(&"requests"));
    assert!(pinned_names("archkeel-python-analyzer@3.10").is_none());
}
