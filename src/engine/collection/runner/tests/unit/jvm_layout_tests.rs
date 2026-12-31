// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::unread_production;
use crate::producers::Detection;
use crate::project_detect::{detect_single_language, discovery_projects};
use crate::repository::tests::Scratch;
use crate::repository::Root;
use archkeel_facts::language::Language;
use std::path::Path;

fn project(name: &str, files: &[(&str, &str)]) -> Scratch {
    let dir = crate::repository::tests::scratch(name);
    for (path, text) in files {
        let file = dir.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
    crate::tests::commit(&dir);
    dir
}

fn standalone(dir: &Path) -> Result<(Language, Vec<String>, String), String> {
    let root = Root::of(dir.to_str().unwrap()).unwrap();
    let listing = crate::git::listing(root.path()).unwrap();
    let mut files = super::ProjectTree::new(&root, &listing).unwrap();
    detect_single_language(&mut files, &mut Detection::default(), ".")
        .map(|scan| (scan.language.as_language(), scan.roots, scan.namespace))
        .map_err(|refusal| refusal.to_string())
}

fn discovered(dir: &Path) -> Vec<(String, Language, Vec<String>)> {
    let root = Root::of(dir.to_str().unwrap()).unwrap();
    let listing = crate::git::listing(root.path()).unwrap();
    let mut files = super::ProjectTree::new(&root, &listing).unwrap();
    let mut failures = Vec::new();
    let projects =
        discovery_projects(&mut files, &mut Detection::default(), &mut failures).unwrap();
    assert!(failures.is_empty());
    projects
        .into_iter()
        .map(|(dir, _, scan)| (dir, scan.language.as_language(), scan.roots))
        .collect()
}

#[test]
fn a_maven_project_scans_its_main_java_sources() {
    let dir = project(
        "jvm-maven",
        &[
            ("pom.xml", "<project/>"),
            ("src/main/java/org/shop/Order.java", "package org.shop;"),
            ("src/main/java11/org/shop/Client.java", "package org.shop;"),
            ("src/test/java/org/shop/OrderTest.java", "package org.shop;"),
            ("src/test/resources/sample/pom.xml", "<project/>"),
            ("src/test/resources/sample/src/main/java/Other.java", ""),
        ],
    );
    // Standalone reads the production set; the collector states the test set and the
    // multi-release directory, which are no roots.
    let roots = ["src/main/java/org/shop"];
    assert_eq!(
        standalone(&dir),
        Ok((
            Language::Java,
            roots.map(str::to_owned).to_vec(),
            "org.shop".to_owned()
        ))
    );
}

#[test]
fn a_gradle_build_scans_the_sets_of_every_module() {
    let dir = project(
        "jvm-gradle",
        &[
            ("settings.gradle.kts", "include(\":lib\", \":interop:ksp\")"),
            ("build.gradle.kts", ""),
            ("lib/build.gradle.kts", ""),
            ("lib/src/commonMain/kotlin/shop/Order.kt", "package shop"),
            ("lib/src/jvmMain/kotlin/shop/Jvm.kt", "package shop"),
            ("lib/src/jvmTest/java/shop/Fixture.java", "package shop;"),
            ("lib/src/jvmTest/kotlin/shop/OrderTest.kt", "package shop"),
            ("interop/ksp/build.gradle.kts", ""),
            (
                "interop/ksp/src/main/kotlin/shop/ksp/Ksp.kt",
                "package shop.ksp",
            ),
            (
                "interop/ksp/src/test/kotlin/shop/ksp/KspTest.kt",
                "package shop.ksp",
            ),
        ],
    );
    // The Java fixture lies only in a test set, so the production sets decide: Kotlin. The
    // collector states the test files, which are no roots.
    let roots = [
        "interop/ksp/src/main/kotlin/shop",
        "lib/src/commonMain/kotlin/shop",
        "lib/src/jvmMain/kotlin/shop",
    ];
    assert_eq!(
        standalone(&dir),
        Ok((
            Language::Kotlin,
            roots.map(str::to_owned).to_vec(),
            "shop".to_owned()
        ))
    );
    // Discovery probes each manifest directory: each module is one project for each language,
    // and the root build file owns no source set of its own.
    let ksp = [
        "interop/ksp/src/main/kotlin/shop/ksp",
        "interop/ksp/src/test/kotlin/shop/ksp",
    ];
    let lib = [
        "lib/src/commonMain/kotlin/shop",
        "lib/src/jvmMain/kotlin/shop",
        "lib/src/jvmTest/kotlin/shop",
    ];
    assert_eq!(
        discovered(&dir),
        [
            (
                "interop/ksp".to_owned(),
                Language::Kotlin,
                ksp.map(str::to_owned).to_vec()
            ),
            (
                "lib".to_owned(),
                Language::Java,
                vec!["lib/src/jvmTest/java/shop".to_owned()]
            ),
            (
                "lib".to_owned(),
                Language::Kotlin,
                lib.map(str::to_owned).to_vec()
            ),
        ]
    );
}

#[test]
fn every_set_that_is_no_test_set_is_a_production_set() {
    let dir = project(
        "jvm-other-sets",
        &[
            ("pom.xml", "<project/>"),
            (
                "src/main/java/shop/orders/Order.java",
                "package shop.orders;",
            ),
            ("src/latest/java/shop/latest/A.java", "package shop.latest;"),
            (
                "src/contest/java/shop/contest/B.java",
                "package shop.contest;",
            ),
            (
                "src/testFixtures/java/shop/fixtures/C.java",
                "package shop.fixtures;",
            ),
            (
                "src/integrationTest/java/shop/it/DTest.java",
                "package shop.it;",
            ),
            (
                "src/test/java/shop/orders/OrderTest.java",
                "package shop.orders;",
            ),
        ],
    );
    let roots = [
        "src/contest/java/shop",
        "src/latest/java/shop",
        "src/main/java/shop",
        "src/testFixtures/java/shop",
    ];
    assert_eq!(
        standalone(&dir),
        Ok((
            Language::Java,
            roots.map(str::to_owned).to_vec(),
            "shop".to_owned()
        ))
    );
}

#[test]
fn a_git_ignored_manifest_or_source_is_not_detected() {
    let sources = [("src/main/java/shop/Order.java", "package shop;")];
    let ignored_manifest = project(
        "jvm-ignored-manifest",
        &[
            (".gitignore", "pom.xml\n"),
            ("pom.xml", "<project/>"),
            sources[0],
        ],
    );
    let ignored_source = project(
        "jvm-ignored-source",
        &[
            (".gitignore", "*.java\n"),
            ("pom.xml", "<project/>"),
            sources[0],
        ],
    );
    for dir in [ignored_manifest, ignored_source] {
        let refusal = standalone(&dir).unwrap_err();
        assert!(
            refusal.contains("no deterministic single-language project"),
            "{refusal}"
        );
    }
}

#[test]
fn a_mixed_java_and_kotlin_project_is_stated_never_one_silent_language() {
    let dir = project(
        "jvm-mixed",
        &[
            ("build.gradle", ""),
            ("src/main/java/shop/Order.java", "package shop;"),
            ("src/main/kotlin/shop/Stock.kt", "package shop"),
        ],
    );
    let refusal = standalone(&dir).unwrap_err();
    assert!(
        refusal.contains("ambiguous project layout (java, kotlin)"),
        "{refusal}"
    );
    // Discovery admits one scope for each language in the same directory.
    assert_eq!(
        discovered(&dir),
        [
            (
                ".".to_owned(),
                Language::Java,
                vec!["src/main/java/shop".to_owned()]
            ),
            (
                ".".to_owned(),
                Language::Kotlin,
                vec!["src/main/kotlin/shop".to_owned()]
            ),
        ]
    );
}

#[test]
fn a_build_without_a_standard_source_set_is_refused() {
    let dir = project(
        "jvm-unsupported",
        &[
            ("pom.xml", "<project/>"),
            ("source/shop/Order.java", "package shop;"),
        ],
    );
    let refusal = standalone(&dir).unwrap_err();
    assert!(
        refusal.contains("no deterministic single-language project"),
        "{refusal}"
    );
}

#[test]
fn sources_without_one_shared_package_keep_their_source_sets_as_roots() {
    // benerator-ce (#3082): a demo set beside the main set, and two top packages in the main set.
    let dir = project(
        "jvm-two-packages",
        &[
            ("pom.xml", "<project/>"),
            ("src/main/java/org/shop/Order.java", "package org.shop;"),
            ("src/main/java/com/stock/Stock.java", "package com.stock;"),
            ("src/demo/java/shop/Demo.java", "package shop;"),
        ],
    );
    assert_eq!(
        standalone(&dir).unwrap(),
        (
            Language::Java,
            vec!["src/demo/java".to_owned(), "src/main/java".to_owned()],
            String::new()
        )
    );
    let dir = project(
        "kotlin-two-packages",
        &[
            ("build.gradle.kts", ""),
            ("src/main/kotlin/org/shop/Order.kt", "package org.shop"),
            ("src/main/kotlin/com/stock/Stock.kt", "package com.stock"),
        ],
    );
    assert_eq!(
        standalone(&dir).unwrap(),
        (
            Language::Kotlin,
            vec!["src/main/kotlin".to_owned()],
            String::new()
        )
    );
}

#[test]
fn a_detected_scan_refuses_a_production_file_outside_its_roots() {
    let roots = vec!["src/main/java/shop".to_owned()];
    let tracked = [
        "src/main/java/shop/A.java",
        "src/test/java/shop/ATest.java",
        "src/main/java21/shop/A.java",
        "tests/src/main/java/shop/C.java",
        "src/main/kotlin/shop/K.kt",
        "tools/src/shop/B.java",
        "src/shop/U.kt",
    ]
    .map(String::from);
    let claimed = |path: &str| path.starts_with("src/main/kotlin/");
    // Read, a test source, a multi-release source, a test module and a Kotlin source set are
    // stated; a file of either language in no source set is not.
    let refusal = unread_production(&tracked, &roots, claimed, "pom.xml", "java")
        .unwrap_err()
        .to_string();
    assert!(
        refusal.contains("pom.xml: 2 tracked .java or .kt files lie outside the detected java"),
        "{refusal}"
    );
    assert!(refusal.contains("tools/src/shop/B.java"), "{refusal}");
    assert!(refusal.contains("src/shop/U.kt"), "{refusal}");
    assert!(refusal.contains("declare scan"), "{refusal}");
    assert!(unread_production(&tracked[..5], &roots, claimed, "pom.xml", "java").is_ok());
}

#[test]
fn gradle_modules_named_after_their_directory_are_discovered_and_scanned() {
    let dir = project(
        "jvm-named-gradle",
        &[
            (
                "settings.gradle",
                "include 'visible', 'hidden-core', 'nested:kts-mod'",
            ),
            ("build.gradle", ""),
            ("visible/build.gradle", ""),
            (
                "visible/src/main/java/shop/api/Api.java",
                "package shop.api;",
            ),
            (
                "hidden-core/hidden-core.gradle",
                "description = 'named module'",
            ),
            (
                "hidden-core/src/main/java/shop/orders/Order.java",
                "package shop.orders;",
            ),
            ("nested/kts-mod/kts-mod.gradle.kts", ""),
            (
                "nested/kts-mod/src/main/java/shop/kts/Helper.java",
                "package shop.kts;",
            ),
            (
                "nested/kts-mod/src/test/kotlin/shop/kts/HelperTest.kt",
                "package shop.kts",
            ),
        ],
    );
    assert_eq!(
        discovered(&dir),
        [
            (
                "hidden-core".to_owned(),
                Language::Java,
                vec!["hidden-core/src/main/java/shop/orders".to_owned()]
            ),
            (
                "nested/kts-mod".to_owned(),
                Language::Java,
                vec!["nested/kts-mod/src/main/java/shop/kts".to_owned()]
            ),
            (
                "nested/kts-mod".to_owned(),
                Language::Kotlin,
                vec!["nested/kts-mod/src/test/kotlin/shop/kts".to_owned()]
            ),
            (
                "visible".to_owned(),
                Language::Java,
                vec!["visible/src/main/java/shop/api".to_owned()]
            ),
        ]
    );
    assert_eq!(
        standalone(&dir),
        Ok((
            Language::Java,
            vec![
                "hidden-core/src/main/java/shop".to_owned(),
                "nested/kts-mod/src/main/java/shop".to_owned(),
                "visible/src/main/java/shop".to_owned(),
            ],
            "shop".to_owned()
        ))
    );
}

#[test]
fn unrelated_gradle_scripts_do_not_declare_a_module() {
    assert!(super::is_module_file("hidden-core", "hidden-core.gradle"));
    assert!(super::is_module_file(
        "hidden-core",
        "hidden-core.gradle.kts"
    ));
    assert!(!super::is_module_file("hidden-core", "other.gradle"));
    assert!(!super::is_module_file("hidden-core", "other.gradle.kts"));
    assert!(!super::is_module_file("", "root.gradle"));
    assert!(!super::is_module_file(".", "root.gradle"));
    assert!(!super::is_module_file("settings", "settings.gradle"));
    assert!(!super::is_module_file("settings", "settings.gradle.kts"));
    assert!(!super::is_module_file("hidden-core", ".gradle"));

    let dir = project(
        "jvm-unrelated-gradle",
        &[
            ("build.gradle", ""),
            ("visible/build.gradle", ""),
            (
                "visible/src/main/java/shop/api/Api.java",
                "package shop.api;",
            ),
            ("unrelated/helper.gradle", ""),
            (
                "unrelated/src/main/java/shop/orders/Order.java",
                "package shop.orders;",
            ),
            ("unrelated-kts/script.gradle.kts", ""),
            (
                "unrelated-kts/src/main/java/shop/other/Other.java",
                "package shop.other;",
            ),
        ],
    );
    assert_eq!(
        discovered(&dir),
        [(
            "visible".to_owned(),
            Language::Java,
            vec!["visible/src/main/java/shop/api".to_owned()]
        )]
    );
    let refusal = standalone(&dir).unwrap_err();
    assert!(
        refusal.contains("unrelated/src/main/java/shop/orders/Order.java"),
        "{refusal}"
    );
    assert!(
        refusal.contains("unrelated-kts/src/main/java/shop/other/Other.java"),
        "{refusal}"
    );
}

#[test]
fn a_git_ignored_named_gradle_file_is_not_discovered() {
    let dir = project(
        "jvm-ignored-named-gradle",
        &[
            (".gitignore", "hidden-core/hidden-core.gradle\n"),
            ("build.gradle", ""),
            ("visible/build.gradle", ""),
            (
                "visible/src/main/java/shop/api/Api.java",
                "package shop.api;",
            ),
            ("hidden-core/hidden-core.gradle", ""),
            (
                "hidden-core/src/main/java/shop/orders/Order.java",
                "package shop.orders;",
            ),
        ],
    );
    assert_eq!(
        discovered(&dir),
        [(
            "visible".to_owned(),
            Language::Java,
            vec!["visible/src/main/java/shop/api".to_owned()]
        )]
    );
}
