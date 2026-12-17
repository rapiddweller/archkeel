// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The scan-root checks of `ir/coverage.py`, case by case (AD-384).

use super::Roots;

fn roots<'a>(roots: &'a [String], files: &[(&'a str, &'a str)]) -> Roots<'a> {
    Roots::new(roots, files.to_vec(), &[])
}

fn texts(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

#[test]
fn a_root_holds_the_files_below_it_and_no_other() {
    let given = texts(&["src", "./lib/"]);
    let found = roots(&given, &[]);
    assert!(found.under("src/a.rs"));
    assert!(found.under("./src/b/c.rs"));
    assert!(found.under("lib/x.rs"));
    assert!(!found.under("srcx/a.rs"));
    assert!(!found.under("/src/a.rs"));
    assert!(!found.under("other/src/a.rs"));
}

#[test]
fn an_absolute_root_holds_nothing_and_a_dot_root_holds_each_relative_file() {
    let absolute = texts(&["/src"]);
    assert!(!roots(&absolute, &[]).under("src/a.rs"));
    let dot = texts(&["."]);
    assert!(roots(&dot, &[]).under("a.rs"));
    assert!(roots(&dot, &[]).under("x/y/a.rs"));
}

#[test]
fn a_package_directory_steps_up_one_part_for_each_module_part_below_the_first() {
    // `app.core.deep.leaf` in `src/core/deep/leaf.rs`: the directory of `app.core` is `src/core`.
    let given = texts(&["src/core"]);
    let files = [
        ("app.core", "src/core/mod.rs"),
        ("app.core.deep.leaf", "src/core/deep/leaf.rs"),
    ];
    let found = roots(&given, &files);
    assert!(found.covers_packages(&["app.core"]));
    // The root `src/core/deep` does not hold the directory `src/core` of the package.
    let narrow = texts(&["src/core/deep"]);
    assert!(!roots(&narrow, &files).covers_packages(&["app.core"]));
}

#[test]
fn a_package_without_a_module_or_a_run_without_roots_is_not_covered() {
    let given = texts(&["src"]);
    let files = [("app.a", "src/a.rs")];
    assert!(!roots(&given, &files).covers_packages(&["app.missing"]));
    assert!(!roots(&[], &files).covers_packages(&["app"]));
    // No package and no exact module still needs a root (`scan_covers_exact_modules`).
    assert!(roots(&given, &files).covers(&[]));
    assert!(!roots(&[], &files).covers(&[]));
}

#[test]
fn an_exact_module_needs_its_own_file_under_a_root() {
    let given = texts(&["src"]);
    let files = [("app.a", "src/a.rs"), ("app.b", "gen/b.rs")];
    assert!(roots(&given, &files).covers(&["app.a"]));
    assert!(!roots(&given, &files).covers(&["app.b"]));
    assert!(!roots(&given, &files).covers(&["app.c"]));
}

#[test]
fn namespace_packages_need_all_observed_portions_below_roots() {
    let given = texts(&["first", "second"]);
    let files = [
        ("app.client", "first/app/client.py"),
        ("app.service", "second/app/service.py"),
    ];
    let packages = texts(&["app"]);
    assert!(Roots::new(&given, files.to_vec(), &packages).covers(&["app"]));
    assert!(!Roots::new(&given[..1], files.to_vec(), &packages).covers(&["app"]));
    assert!(!Roots::new(&given, files.to_vec(), &packages).covers(&["missing"]));
    assert!(!Roots::new(&given, files.to_vec(), &[]).covers(&["app"]));
}

#[test]
fn a_directory_is_scanned_only_when_a_root_holds_it() {
    let roots = ["src".to_owned()];
    let roots = Roots::new(&roots, Vec::new(), &[]);
    assert!(roots.covers_directory("src/domain") && roots.covers_directory("src"));
    assert!(!roots.covers_directory("lib") && !roots.covers_directory("/src/domain"));
    assert!(
        roots.covers_directory(""),
        "the repository root owns what the scan holds"
    );
    let empty: [String; 0] = [];
    assert!(
        !Roots::new(&empty, Vec::new(), &[]).covers_directory(""),
        "an empty root list covers no directory, not even the repository root"
    );
    let narrow = ["src/domain".to_owned()];
    let narrow = Roots::new(&narrow, Vec::new(), &[]);
    assert!(
        !narrow.covers_directory("src"),
        "a directory above the only root is not scanned"
    );
    assert!(!narrow.covers_directory("src/data"));
}

#[test]
fn a_climbing_or_absolute_or_partial_directory_is_not_scanned() {
    let roots = ["src/domain".to_owned()];
    let roots = Roots::new(&roots, Vec::new(), &[]);
    assert!(roots.covers_directory("src/domain/deep"));
    assert!(
        !roots.covers_directory("src/domain/../../outside"),
        "`..` is refused"
    );
    assert!(
        !roots.covers_directory("src/../src/domain"),
        "even when it resolves inside"
    );
    assert!(
        !roots.covers_directory("/src/domain"),
        "an absolute path holds nothing"
    );
    let partial = ["src/dom".to_owned()];
    let partial = Roots::new(&partial, Vec::new(), &[]);
    assert!(
        !partial.covers_directory("src/domain"),
        "a root holds whole parts, not a prefix of a name"
    );
    assert!(!roots.covers_directory("src/dom"));
}
