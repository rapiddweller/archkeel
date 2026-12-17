// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

const PYTHON: &str = "archkeel-python-analyzer";
const FAMILIES: [&str; 4] = [
    PYTHON,
    "archkeel-dart-analyzer",
    "archkeel-typescript-imports",
    "archkeel-rust-imports",
];

#[test]
fn each_list_is_sorted_and_has_no_duplicate() {
    for table in [TABLE, archkeel_facts::SDK_LIBRARIES] {
        let lines: Vec<&str> = table.lines().collect();
        assert!(lines.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(lines.iter().all(|line| line.split(' ').count() == 2));
    }
    for family in FAMILIES {
        let names = standard_library(family);
        assert!(names.windows(2).all(|pair| pair[0] < pair[1]), "{family}");
    }
    assert!(standard_library(PYTHON).contains(&"os"));
    assert!(!standard_library(PYTHON).contains(&"requests"));
    // A name of the build, not of the standard library, is outside the list.
    assert!(!standard_library(PYTHON).contains(&"xxsubtype"));
    assert!(standard_library("archkeel-typescript-imports").is_empty());
    assert_eq!(standard_library("archkeel-dart-analyzer").len(), 1);
    // A versioned key reads the whole family.
    assert_eq!(
        standard_library("archkeel-python-analyzer@3.12"),
        standard_library(PYTHON)
    );
}

#[test]
fn a_name_of_only_some_versions_is_not_standard_everywhere() {
    let everywhere = standard_library_everywhere(PYTHON);
    assert!(everywhere.contains(&"os"));
    // `distutils` left the standard library in 3.12; `_interpreters` arrived in 3.13.
    assert!(standard_library(PYTHON).contains(&"distutils"));
    assert!(!everywhere.contains(&"distutils"));
    assert!(!everywhere.contains(&"_interpreters"));
    for family in &FAMILIES[1..] {
        assert_eq!(
            standard_library_everywhere(family),
            standard_library(family)
        );
    }
    assert_eq!(standard_library("archkeel-rust-imports").len(), 3);
}

#[test]
fn each_versioned_key_uses_only_its_own_table() {
    let at = |minor: &str| standard_library_at(&format!("{PYTHON}@3.{minor}"));
    let (at_311, at_312, at_313) = (at("11").unwrap(), at("12").unwrap(), at("13").unwrap());
    assert!(at_311.contains(&"distutils"));
    assert!(!at_312.contains(&"distutils"));
    assert!(!at_312.contains(&"_interpreters"));
    assert!(at_313.contains(&"_interpreters"));
    assert!(at("10").is_none());
    assert_eq!(
        standard_library_at("archkeel-rust-imports").unwrap().len(),
        3
    );
    assert_eq!(
        standard_library_at("archkeel-typescript-imports"),
        Some(Vec::new())
    );
}

#[test]
fn the_sdk_libraries_are_the_pinned_rows_of_the_family() {
    let dart = sdk_libraries("archkeel-dart-analyzer");
    assert_eq!(dart.len(), 22);
    assert!(dart.contains(&"dart.io"));
    for family in [
        PYTHON,
        "archkeel-typescript-imports",
        "archkeel-rust-imports",
    ] {
        assert!(sdk_libraries(family).is_empty());
    }
}
