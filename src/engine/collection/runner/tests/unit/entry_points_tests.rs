// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// The entry points that manifests declare and files show (#2040, AD-1140, #2914).

use std::fs;

use crate::cargo_metadata::CargoMetadata;
use crate::producers::{entry_points, ScannedFile};
use crate::repository::tests::{scratch, Scratch};
use crate::repository::Root;
use archkeel_facts::cargo::CargoMetadataState;
use archkeel_facts::data::entry_points::{EntryBasis, EntryKind, EntryPoints};
use archkeel_facts::envelope::Profile;
use archkeel_facts::request::{Resolver, RustSettings};
use archkeel_source::ReadScope;

/// The read scope of a Python run on the files of `tree`: the files that it wrote.
fn inventory(files: &[(&str, &str)]) -> ReadScope {
    ReadScope::Inventory(std::sync::Arc::new(
        files.iter().map(|(path, _)| (*path).to_owned()).collect(),
    ))
}

fn tree(files: &[(&str, &str)]) -> (Scratch, Root) {
    let base = scratch("entry");
    for (path, text) in files {
        let target = base.join(path);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(target, text).unwrap();
    }
    let root = Root::of(base.to_str().unwrap()).unwrap();
    (base, root)
}

/// The scanned files with a module name that the tests do not read.
fn scanned<'a>(paths: &[&'a str]) -> Vec<ScannedFile<'a>> {
    paths
        .iter()
        .map(|path| ScannedFile { module: "m", path })
        .collect()
}

fn names(found: &EntryPoints) -> Vec<(EntryKind, EntryBasis, &str)> {
    found
        .entries
        .iter()
        .map(|entry| (entry.kind, entry.basis, entry.name.as_str()))
        .collect()
}

fn read_rust(root: &Root, files: &[ScannedFile<'_>]) -> EntryPoints {
    let mut cargo = CargoMetadata::new();
    let state = cargo.snapshot_for_roots(root, &[".".to_owned()], &[]);
    entry_points(
        Profile::Rust,
        root,
        None,
        files,
        Some(&Resolver::Rust(RustSettings {
            cargo_metadata: state,
            ..Default::default()
        })),
        &ReadScope::Whole,
    )
    .unwrap()
}

#[test]
fn python_scripts_and_a_main_module_each_carry_their_evidence() {
    let files = [
        (
            "pyproject.toml",
            "[project.scripts]\ntool = \"pkg.cli:main\"\n[project.gui-scripts]\nwin = \"pkg.gui:run\"\n",
        ),
        ("pkg/__main__.py", "print('x')\n"),
    ];
    let (_base, root) = tree(&files);
    let found = entry_points(
        Profile::Python,
        &root,
        None,
        &[
            ScannedFile {
                module: "pkg.__main__",
                path: "pkg/__main__.py",
            },
            ScannedFile {
                module: "pkg.cli",
                path: "pkg/cli.py",
            },
        ],
        None,
        &inventory(&files),
    )
    .unwrap();
    assert_eq!(
        names(&found),
        [
            (EntryKind::PythonScript, EntryBasis::Declared, "tool"),
            (EntryKind::PythonGuiScript, EntryBasis::Declared, "win"),
            (
                EntryKind::PythonMainModule,
                EntryBasis::Observed,
                "pkg.__main__"
            ),
        ]
    );
    let first = &found.entries[0];
    assert_eq!(first.target.as_deref(), Some("pkg.cli:main"));
    assert_eq!(first.evidence.path, "pyproject.toml");
    assert_eq!(first.evidence.key.as_deref(), Some("project.scripts.tool"));
    assert_eq!(found.entries[2].evidence.key, None);
    assert!(found.unread.is_empty());
}

#[test]
fn a_python_project_without_entry_evidence_has_an_empty_proven_read() {
    let files = [("pkg/a.py", "x = 1\n")];
    let (_base, root) = tree(&files);
    let found = entry_points(
        Profile::Python,
        &root,
        None,
        &scanned(&["pkg/a.py"]),
        None,
        &inventory(&files),
    )
    .unwrap();
    assert_eq!(found, EntryPoints::default());
}

#[test]
fn an_unreadable_pyproject_is_unread_not_empty() {
    let files = [("pyproject.toml", "[project\n")];
    let (_base, root) = tree(&files);
    let found = entry_points(Profile::Python, &root, None, &[], None, &inventory(&files)).unwrap();
    assert!(found.entries.is_empty());
    assert_eq!(found.unread, ["pyproject.toml: cannot be read"]);
}

#[test]
fn cargo_bins_all_use_the_single_cargo_target_basis() {
    let (_base, root) = tree(&[
        ("Cargo.toml", "[workspace]\nmembers = [\"app\"]\n"),
        (
            "app/Cargo.toml",
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n[[bin]]\nname = \"tool\"\npath = \"src/tool_main.rs\"\n",
        ),
        ("app/src/tool_main.rs", "fn main() {}\n"),
        ("app/src/main.rs", "fn main() {}\n"),
        ("app/src/bin/extra.rs", "fn main() {}\n"),
        ("app/src/bin/nested/main.rs", "fn main() {}\n"),
        ("app/src/lib.rs", ""),
    ]);
    let files = [
        "app/src/tool_main.rs",
        "app/src/main.rs",
        "app/src/bin/extra.rs",
        "app/src/bin/nested/main.rs",
        "app/src/lib.rs",
    ];
    let found = read_rust(&root, &scanned(&files));
    let mut got = names(&found);
    got.sort_by_key(|(_, _, name)| *name);
    assert_eq!(
        got,
        [
            (EntryKind::CargoBin, EntryBasis::CargoTarget, "app"),
            (EntryKind::CargoBin, EntryBasis::CargoTarget, "extra"),
            (EntryKind::CargoBin, EntryBasis::CargoTarget, "nested"),
            (EntryKind::CargoBin, EntryBasis::CargoTarget, "tool"),
        ]
    );
    let tool = found
        .entries
        .iter()
        .find(|entry| entry.name == "tool")
        .unwrap();
    assert_eq!(tool.target.as_deref(), Some("app/src/tool_main.rs"));
    assert_eq!(tool.evidence.path, "app/Cargo.toml");
    assert_eq!(tool.evidence.key.as_deref(), Some("target.bin=tool"));
    let app = found
        .entries
        .iter()
        .find(|entry| entry.name == "app")
        .unwrap();
    assert_eq!(app.target.as_deref(), Some("app/src/main.rs"));
    assert_eq!(app.evidence.path, "app/Cargo.toml");
    assert_eq!(app.evidence.key.as_deref(), Some("target.bin=app"));
    assert!(found.unread.is_empty());
}

#[test]
fn autobins_false_and_a_declared_name_are_resolved_by_cargo_metadata() {
    let (_base, root) = tree(&[
        (
            "a/Cargo.toml",
            "[package]\nname = \"a\"\nversion = \"0.1.0\"\nautobins = false\n",
        ),
        ("a/src/lib.rs", ""),
        ("a/src/main.rs", "fn main() {}\n"),
        (
            "b/Cargo.toml",
            "[package]\nname = \"b\"\nversion = \"0.1.0\"\n[[bin]]\nname = \"b\"\n",
        ),
        ("b/src/main.rs", "fn main() {}\n"),
    ]);
    let found = read_rust(&root, &scanned(&["a/src/main.rs", "b/src/main.rs"]));
    assert_eq!(
        names(&found),
        [(EntryKind::CargoBin, EntryBasis::CargoTarget, "b")]
    );
    assert_eq!(found.entries[0].target.as_deref(), Some("b/src/main.rs"));
}

#[test]
fn a_rust_manifest_that_cannot_be_parsed_is_unread_with_cargo_version() {
    let (_base, root) = tree(&[("Cargo.toml", "[package\n"), ("src/main.rs", "")]);
    let found = read_rust(&root, &scanned(&["src/main.rs"]));
    assert!(found.entries.is_empty());
    assert_eq!(found.unread.len(), 1);
    assert!(
        found.unread[0].contains("cargo metadata"),
        "expected cargo metadata failure, got: {}",
        found.unread[0]
    );
    assert!(
        found.unread[0].contains("cargo "),
        "expected cargo version in failure, got: {}",
        found.unread[0]
    );
}

#[test]
fn not_provided_cargo_metadata_is_unread_never_empty() {
    let (_base, root) = tree(&[
        (
            "Cargo.toml",
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
        ),
        ("src/main.rs", "fn main() {}\n"),
    ]);
    let found = entry_points(
        Profile::Rust,
        &root,
        None,
        &scanned(&["src/main.rs"]),
        Some(&Resolver::Rust(RustSettings {
            cargo_metadata: CargoMetadataState::NotProvided,
            ..Default::default()
        })),
        &ReadScope::Whole,
    )
    .unwrap();
    assert!(found.entries.is_empty());
    assert_eq!(found.unread, ["Cargo metadata was not provided"]);
}

#[test]
fn nested_package_does_not_inherit_the_repository_command() {
    let (_base, root) = tree(&[
        ("package.json", r#"{"bin":{"parent":"main.js"}}"#),
        ("web/package.json", r#"{"bin":{"web":"run.js"}}"#),
    ]);
    let files = scanned(&["web/src/main.ts"]);
    let found = entry_points(
        Profile::TypeScript,
        &root,
        Some("web/tsconfig.json"),
        &files,
        None,
        &ReadScope::Whole,
    )
    .unwrap();
    assert_eq!(found.entries.len(), 1);
    assert_eq!(found.entries[0].name, "web");
    assert_eq!(found.entries[0].evidence.path, "web/package.json");
}

#[test]
fn package_json_declares_bin_and_main() {
    let (_base, root) = tree(&[
        (
            "package.json",
            "{\"name\":\"lib\",\"main\":\"dist/index.js\",\"bin\":{\"lib-cli\":\"bin/cli.js\"}}",
        ),
        (
            "tools/package.json",
            "{\"name\":\"solo\",\"bin\":\"run.js\"}",
        ),
        ("src/index.ts", ""),
    ]);
    let found = entry_points(
        Profile::TypeScript,
        &root,
        None,
        &scanned(&["src/index.ts", "tools/run.ts"]),
        None,
        &ReadScope::Whole,
    )
    .unwrap();
    assert_eq!(
        names(&found),
        [
            (EntryKind::PackageBin, EntryBasis::Declared, "lib-cli"),
            (EntryKind::PackageMain, EntryBasis::Declared, "lib"),
            (EntryKind::PackageBin, EntryBasis::Declared, "solo"),
        ]
    );
    assert_eq!(
        found.entries[0].evidence.key.as_deref(),
        Some("bin.lib-cli")
    );
    assert_eq!(found.entries[1].target.as_deref(), Some("dist/index.js"));
}

#[test]
fn a_package_json_that_cannot_be_read_is_unread() {
    let (_base, root) = tree(&[("package.json", "{\"bin\": 3, \"main\": []}")]);
    let found = entry_points(
        Profile::TypeScript,
        &root,
        None,
        &[],
        None,
        &ReadScope::Whole,
    )
    .unwrap();
    assert!(found.entries.is_empty());
    assert_eq!(found.unread.len(), 2);
}

#[test]
fn a_language_without_a_reader_has_no_list() {
    let (_base, root) = tree(&[("pubspec.yaml", "name: x\n")]);
    assert_eq!(
        entry_points(Profile::Dart, &root, None, &[], None, &ReadScope::Whole),
        None
    );
}

#[test]
fn a_scoped_package_name_installs_its_last_part_as_the_command() {
    let (_base, root) = tree(&[
        (
            "package.json",
            "{\"name\":\"@acme/tool\",\"bin\":\"cli.js\"}",
        ),
        (
            "x/package.json",
            "{\"name\":\"@acme/multi\",\"bin\":{\"@acme/one\":\"one.js\"}}",
        ),
    ]);
    let found = entry_points(
        Profile::TypeScript,
        &root,
        None,
        &scanned(&["x/a.ts"]),
        None,
        &ReadScope::Whole,
    )
    .unwrap();
    assert_eq!(
        names(&found),
        [
            (EntryKind::PackageBin, EntryBasis::Declared, "tool"),
            (EntryKind::PackageBin, EntryBasis::Declared, "one"),
        ]
    );
    assert_eq!(found.entries[0].evidence.key.as_deref(), Some("bin"));
    assert_eq!(
        found.entries[1].evidence.key.as_deref(),
        Some("bin.@acme/one")
    );
}

#[test]
fn a_dot_prefixed_file_is_no_default_binary() {
    let (_base, root) = tree(&[
        (
            "Cargo.toml",
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        ),
        ("src/bin/.hidden.rs", "fn main() {}\n"),
        ("src/bin/.dir/main.rs", "fn main() {}\n"),
        ("src/bin/shown.rs", "fn main() {}\n"),
    ]);
    let files = scanned(&[
        "src/bin/.hidden.rs",
        "src/bin/.dir/main.rs",
        "src/bin/shown.rs",
    ]);
    let found = read_rust(&root, &files);
    assert_eq!(
        names(&found),
        [(EntryKind::CargoBin, EntryBasis::CargoTarget, "shown")]
    );
}
