// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: the walk of the module trees. Each fixture is a small workspace on disk.

use super::*;
use crate::source::walk as list_files;
use archkeel_source::test_tree::Tree;
use archkeel_source::SourceTree;

fn found(files: &[(&str, &str)]) -> Workspace {
    let root = Tree::new(files);
    let mut source = SourceTree::new(&root.path());
    let listed = list_files(&mut source, "").0;
    discover(&mut source, &listed, "ns")
}

fn roots(krate: &Crate) -> Vec<(&str, &str)> {
    krate
        .roots
        .iter()
        .map(|r| (r.module.as_str(), r.rel.as_str()))
        .collect()
}

#[test]
fn only_an_explicit_workspace_request_inherits_the_edition() {
    use manifest::Edition;
    for (field, edition) in [
        ("", Edition::Rust2015),
        ("edition = \"2015\"", Edition::Rust2015),
        ("edition = \"2021\"", Edition::Rust2021),
        ("edition.workspace = true", Edition::Rust2024),
    ] {
        let package = format!("[package]\nname = \"app\"\n{field}\n");
        let workspace = found(&[
            (
                "Cargo.toml",
                "[workspace]\nmembers = [\"app\"]\n[workspace.package]\nedition = \"2024\"\n",
            ),
            ("app/Cargo.toml", &package),
            ("app/src/lib.rs", ""),
        ]);
        assert_eq!(workspace.problems, []);
        assert_eq!(workspace.crates[0].manifest.edition, edition, "{field}");
    }
}

#[test]
fn a_missing_or_unsupported_edition_is_a_manifest_problem() {
    for field in ["edition.workspace = true", "edition = \"2099\""] {
        let package = format!("[package]\nname = \"app\"\n{field}\n");
        let workspace = found(&[("Cargo.toml", &package), ("src/lib.rs", "")]);
        assert!(
            workspace
                .problems
                .iter()
                .any(|p| p.reason.contains("edition")),
            "{field}"
        );
    }
}

#[test]
fn a_package_has_a_primary_root_and_named_secondary_roots() {
    let workspace = found(&[
        ("Cargo.toml", "[workspace]\nmembers = [\"a\"]\n"),
        ("a/Cargo.toml", "[package]\nname = \"my-app\"\n"),
        ("a/src/lib.rs", ""),
        ("a/src/main.rs", ""),
        ("a/src/bin/tool.rs", ""),
        ("a/build.rs", ""),
        ("a/tests/it.rs", ""),
        ("a/examples/demo.rs", ""),
    ]);
    assert_eq!(workspace.problems, []);
    let krate = &workspace.crates[0];
    assert_eq!(krate.ident, "my_app");
    assert_eq!(
        roots(krate),
        [
            ("ns.my_app.build_script", "a/build.rs"),
            ("ns.my_app.example_demo", "a/examples/demo.rs"),
            ("ns.my_app.bin_tool", "a/src/bin/tool.rs"),
            ("ns.my_app", "a/src/lib.rs"),
            ("ns.my_app.bin_my_app", "a/src/main.rs"),
            ("ns.my_app.test_it", "a/tests/it.rs"),
        ]
    );
    assert_eq!(
        krate.primary.as_ref().map(|r| r.rel.as_str()),
        Some("a/src/lib.rs")
    );
}

#[test]
fn a_bin_that_names_the_default_main_file_is_the_main_binary_of_a_package_without_a_library() {
    // `fd-find` names its bin `fd` (#1952): the module is the package, not `bin_fd`.
    let workspace = found(&[
        (
            "Cargo.toml",
            "[package]\nname = \"fd-find\"\n[[bin]]\nname = \"fd\"\npath = \"src/main.rs\"\n",
        ),
        ("src/main.rs", ""),
    ]);
    assert_eq!(workspace.problems, []);
    let krate = &workspace.crates[0];
    assert_eq!(roots(krate), [("ns.fd_find", "src/main.rs")]);
    assert_eq!(
        krate.primary.as_ref().map(|r| r.module.as_str()),
        Some("ns.fd_find")
    );
}

#[test]
fn a_bin_with_another_file_stays_a_secondary_root_of_a_package_with_a_library() {
    let workspace = found(&[
        (
            "Cargo.toml",
            "[package]\nname = \"my-app\"\n[[bin]]\nname = \"tool\"\npath = \"src/main.rs\"\n",
        ),
        ("src/lib.rs", ""),
        ("src/main.rs", ""),
    ]);
    assert_eq!(
        roots(&workspace.crates[0]),
        [
            ("ns.my_app", "src/lib.rs"),
            ("ns.my_app.bin_tool", "src/main.rs")
        ]
    );
}

#[test]
fn two_binaries_of_a_package_without_a_library_give_one_main_root() {
    // `app` at `src/bin/app.rs` has the name of the package and wins; `tool` at `src/main.rs` stays secondary.
    let workspace = found(&[
        (
            "Cargo.toml",
            "[package]\nname = \"app\"\n[[bin]]\nname = \"tool\"\npath = \"src/main.rs\"\n",
        ),
        ("src/main.rs", ""),
        ("src/bin/app.rs", ""),
    ]);
    assert_eq!(workspace.problems, []);
    let krate = &workspace.crates[0];
    assert_eq!(
        roots(krate),
        [
            ("ns.app", "src/bin/app.rs"),
            ("ns.app.bin_tool", "src/main.rs")
        ]
    );
    let modules: std::collections::BTreeSet<_> = krate.roots.iter().map(|r| &r.module).collect();
    assert_eq!(modules.len(), krate.roots.len());
}

#[test]
fn a_test_target_in_its_own_directory_or_named_by_a_path_is_a_secondary_root() {
    let workspace = found(&[
        (
            "a/Cargo.toml",
            "[package]\nname = \"app\"\n[[test]]\nname = \"named\"\npath = \"checks/entry.rs\"\n",
        ),
        ("a/src/lib.rs", ""),
        ("a/tests/it/main.rs", "mod helper;"),
        ("a/tests/it/helper.rs", ""),
        ("a/benches/speed/main.rs", ""),
        ("a/examples/demo/main.rs", ""),
        ("a/checks/entry.rs", ""),
    ]);
    assert_eq!(workspace.problems, []);
    let found: Vec<_> = workspace.crates[0]
        .roots
        .iter()
        .map(|r| (r.module.as_str(), r.rel.as_str(), r.test))
        .collect();
    assert_eq!(
        found,
        [
            ("ns.app.bench_speed", "a/benches/speed/main.rs", true),
            ("ns.app.test_named", "a/checks/entry.rs", true),
            ("ns.app.example_demo", "a/examples/demo/main.rs", true),
            ("ns.app", "a/src/lib.rs", false),
            ("ns.app.test_it", "a/tests/it/main.rs", true),
        ]
    );
}

#[test]
fn a_test_target_path_that_the_scan_did_not_list_is_a_gap() {
    let workspace = found(&[
        (
            "a/Cargo.toml",
            "[package]\nname = \"app\"\n[[bench]]\nname = \"b\"\npath = \"gone.rs\"\n",
        ),
        ("a/src/lib.rs", ""),
    ]);
    assert_eq!(
        workspace
            .problems
            .iter()
            .map(|p| p.reason.as_str())
            .collect::<Vec<_>>(),
        ["The manifest names a source file that the scan did not list: a/gone.rs"]
    );
}

#[test]
fn without_a_library_the_main_binary_is_primary() {
    let workspace = found(&[
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        ("src/main.rs", ""),
    ]);
    assert_eq!(roots(&workspace.crates[0]), [("ns.app", "src/main.rs")]);
}

#[test]
fn a_build_script_outside_the_crate_belongs_to_the_crate_that_holds_the_file() {
    let workspace = found(&[
        (
            "a/Cargo.toml",
            "[package]\nname = \"a\"\nbuild = \"../b/build.rs\"\n",
        ),
        ("a/src/lib.rs", ""),
        ("b/Cargo.toml", "[package]\nname = \"b\"\n"),
        ("b/src/lib.rs", ""),
        ("b/build.rs", ""),
    ]);
    let a = &workspace.crates[0];
    assert_eq!(
        roots(a),
        [
            ("ns.a", "a/src/lib.rs"),
            ("ns.a.build_script", "b/build.rs")
        ]
    );
    // The crate that holds the file is walked after `a` here, but it still lists the file.
    assert!(workspace.crates[1]
        .roots
        .iter()
        .any(|r| r.rel == "b/build.rs"));
}

#[test]
fn a_manifest_that_cannot_be_read_or_names_another_lib_is_a_problem() {
    let workspace = found(&[
        ("bad/Cargo.toml", "[package\n"),
        (
            "lib/Cargo.toml",
            "[package]\nname = \"lib\"\n[lib]\nname = \"other\"\n",
        ),
        ("lib/src/lib.rs", ""),
    ]);
    let reasons: Vec<_> = workspace
        .problems
        .iter()
        .map(|p| (p.file.as_str(), p.reason.as_str()))
        .collect();
    assert_eq!(
        reasons,
        [
            ("bad/Cargo.toml", "Cannot read bad/Cargo.toml: expected `]` at line 1"),
            (
                "lib/Cargo.toml",
                "The library name other differs from the package name lib: a path to it is not read"
            ),
        ]
    );
}

#[test]
fn two_crates_with_one_name_are_a_problem() {
    let workspace = found(&[
        ("a/Cargo.toml", "[package]\nname = \"same\"\n"),
        ("b/Cargo.toml", "[package]\nname = \"same\"\n"),
    ]);
    assert_eq!(
        workspace.problems[0].reason,
        "Two crates have the name same"
    );
}

#[test]
fn a_root_that_the_manifest_names_and_the_listing_lacks_is_a_problem() {
    let workspace = found(&[
        (
            "Cargo.toml",
            "[package]\nname = \"app\"\n[lib]\npath = \"target/lib.rs\"\n",
        ),
        ("target/CACHEDIR.TAG", ""),
        ("target/lib.rs", ""),
    ]);
    let reasons: Vec<_> = workspace
        .problems
        .iter()
        .map(|p| p.reason.as_str())
        .collect();
    assert_eq!(
        reasons,
        ["The manifest names a source file that the scan did not list: target/lib.rs"]
    );
}

const BESIDE: &[(&str, &str)] = &[
    (
        "crates/Cargo.toml",
        "[workspace]\nmembers = [\"app\", \"base\", \"near\", \"shared\"]\n\
         [workspace.dependencies]\nshared = { path = \"shared\" }\n",
    ),
    ("crates/base/Cargo.toml", "[package]\nname = \"base\"\n"),
    ("crates/base/src/lib.rs", "pub fn f() {}\n"),
    ("crates/shared/Cargo.toml", "[package]\nname = \"shared\"\n"),
    ("crates/shared/src/lib.rs", "pub fn g() {}\n"),
    (
        "crates/app/Cargo.toml",
        "[package]\nname = \"app\"\n[dependencies]\nbase = { path = \"../../external/base\" }\n\
         shared = { workspace = true }\n",
    ),
    ("crates/app/src/lib.rs", "use base::f;\nuse shared::g;\n"),
    (
        "crates/near/Cargo.toml",
        "[package]\nname = \"near\"\n[dependencies]\nbase = { path = \"../base\" }\n",
    ),
    ("crates/near/src/lib.rs", "use base::f;\n"),
];

/// A dependency reaches a scanned member only at the directory that its manifest names. A path
/// outside the scan names another crate, also when a member has the same name.
#[test]
fn a_dependency_reaches_the_member_at_the_directory_that_its_manifest_names() {
    let workspace = found(BESIDE);
    let krate = |name: &str| {
        workspace
            .crates
            .iter()
            .find(|krate| krate.manifest.package == name)
            .unwrap()
    };
    assert!(workspace.member_of(krate("app"), "base").unwrap().is_none());
    assert!(workspace
        .member_of(krate("app"), "shared")
        .unwrap()
        .is_some());
    assert!(workspace
        .member_of(krate("near"), "base")
        .unwrap()
        .is_some());
}

/// The import of the outside `base` is external; the one of the member `base` is local.
#[test]
fn an_import_through_an_outside_path_is_external() {
    let facts = crate::collect::tests::run(BESIDE, false);
    let mut targets: Vec<String> = facts
        .imports
        .iter()
        .filter_map(|row| {
            let data = archkeel_facts::ImportFact::data(row.payload());
            data.specifier.as_deref()?.starts_with("base::").then(|| {
                format!(
                    "{} -> {}",
                    data.source_package.as_str(),
                    data.target_package.as_str()
                )
            })
        })
        .collect();
    targets.sort();
    assert_eq!(targets, ["ns.app -> base", "ns.near -> ns.base"]);
}

/// A member reaches a scanned package at the root of the source tree through `path = ".."`.
#[test]
fn a_dependency_reaches_a_package_at_the_tree_root() {
    let workspace = found(&[
        (
            "Cargo.toml",
            "[package]\nname = \"base\"\n[workspace]\nmembers = [\"app\"]\n",
        ),
        ("src/lib.rs", "pub fn f() {}\n"),
        (
            "app/Cargo.toml",
            "[package]\nname = \"app\"\n[dependencies]\nbase = { path = \"..\" }\n",
        ),
        ("app/src/lib.rs", "use base::f;\n"),
    ]);
    let app = workspace
        .crates
        .iter()
        .find(|krate| krate.manifest.package == "app")
        .unwrap();
    assert!(workspace.member_of(app, "base").unwrap().is_some());
}

const RENAMED: &[(&str, &str)] = &[
    (
        "crates/Cargo.toml",
        "[workspace]\nmembers = [\"app\", \"base\"]\n",
    ),
    ("crates/base/Cargo.toml", "[package]\nname = \"base\"\n"),
    ("crates/base/src/lib.rs", "pub fn f() {}\n"),
    (
        "crates/app/Cargo.toml",
        "[package]\nname = \"app\"\n[dependencies]\n\
         local_base = { package = \"base\", path = \"../base\" }\n\
         other_base = { package = \"base\", path = \"../third_party/base\" }\n",
    ),
    (
        "crates/app/src/lib.rs",
        "use local_base::f;\nuse other_base::g;\n",
    ),
];

/// Each written dependency reaches its own destination: the member `base`, or a crate outside.
#[test]
fn a_renamed_dependency_crosses_into_its_own_member() {
    let facts = crate::collect::tests::run(RENAMED, false);
    let mut targets: Vec<String> = facts
        .imports
        .iter()
        .filter_map(|row| {
            let data = archkeel_facts::ImportFact::data(row.payload());
            let written = data.specifier.as_deref()?;
            (written.starts_with("local_base::") || written.starts_with("other_base::"))
                .then(|| format!("{written} -> {}", data.target_package.as_str()))
        })
        .collect();
    targets.sort();
    assert_eq!(
        targets,
        ["local_base::f -> ns.base", "other_base::g -> base"]
    );
}

/// One written dependency with two destinations is a named gap, not an external crate.
#[test]
fn one_written_dependency_with_two_paths_is_a_named_gap() {
    let mut files = RENAMED.to_vec();
    files.retain(|(path, _)| *path != "crates/app/Cargo.toml" && *path != "crates/app/src/lib.rs");
    files.push((
        "crates/app/Cargo.toml",
        "[package]\nname = \"app\"\n[dependencies]\nbase = { path = \"../base\" }\n\
         [dev-dependencies]\nbase = { path = \"../other\" }\n",
    ));
    files.push(("crates/app/src/lib.rs", "use base::f;\n"));
    let facts = crate::collect::tests::run(&files, false);
    let crossing = facts.imports.iter().any(|row| {
        archkeel_facts::ImportFact::data(row.payload())
            .specifier
            .as_deref()
            == Some("base::f")
    });
    assert!(!crossing, "an ambiguous dependency is no import edge");
    assert!(facts
        .gaps
        .iter()
        .any(|gap| gap.title.contains("conflicting destinations: base")));
}
