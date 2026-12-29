// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: the host reads these facts. Each fixture is a small workspace on disk.

use archkeel_facts::protocol::Version;

use super::*;
use crate::reply::Collected;
use archkeel_facts::envelope::Dirty;
use archkeel_facts::envelope::Target;
use archkeel_facts::envelope::{Profile, Provenance};
use archkeel_facts::request::{RustRequest, RustSettings, Scope, SourceInput};
use archkeel_facts::{ImportFact, Record};
use archkeel_source::test_tree::Tree;
use std::collections::BTreeSet;

pub(crate) const WORKSPACE: &str = "[workspace]\nmembers = [\"base\", \"app\"]\n\
    [workspace.dependencies]\nbase = { path = \"base\", package = \"base-crate\" }\n";
pub(crate) const BASE: &str =
    "[package]\nname = \"base-crate\"\n[dependencies]\nserde_json = \"1\"\n";
pub(crate) const APP: &str = "[package]\nname = \"app\"\n[dependencies]\nbase = { workspace = true }\n\
    renamed = { package = \"other-crate\", version = \"1\" }\nserde_json = \"1\"\n\
    [features]\ndump = []\n";

fn facts(files: &[(&str, &str)]) -> Collected {
    run(files, false)
}

fn collect_fixture(files: &[(&str, &str)], exclude_tests: bool, provide_cargo: bool) -> Collected {
    let root = Tree::new(files);
    let cargo_metadata = if provide_cargo {
        crate::test_cargo::state_for(&root.path(), &["crates".to_owned()])
    } else {
        archkeel_facts::cargo::CargoMetadataState::NotProvided
    };
    let request = RustRequest {
        protocol_version: Version::V17,
        source: SourceInput {
            root: root.path(),
            git_head: "a".repeat(40),
            dirty: Dirty::Known(false),
        },
        scope: Scope {
            roots: vec!["crates".to_owned()],
            namespace: "ns".to_owned(),
            exclude_test_sources: Some(exclude_tests),
        },
        resolver: RustSettings {
            cargo_metadata,
            ..RustSettings::default()
        },
    };
    collect(
        &request,
        Provenance::native(Profile::Rust, ("1", "d"), ("1.88.0", "1.88")),
        None,
        None,
        &[],
    )
}

pub(crate) fn run(files: &[(&str, &str)], exclude_tests: bool) -> Collected {
    collect_fixture(files, exclude_tests, true)
}

fn workspace(app_source: &str) -> Collected {
    facts(&[
        ("crates/Cargo.toml", WORKSPACE),
        ("crates/base/Cargo.toml", BASE),
        ("crates/base/src/lib.rs", "pub fn f() {}"),
        ("crates/app/Cargo.toml", APP),
        ("crates/app/src/lib.rs", app_source),
    ])
}

/// The record of a dependency that a manifest declares: its path is `<section>: <name>`.
pub(crate) fn is_declared(record: &Record<ImportFact>) -> bool {
    let specifier = record
        .payload()
        .data()
        .specifier
        .clone()
        .unwrap_or_default();
    specifier.contains("dependencies: ")
}

/// The targets of the edges that source writes: a declared dependency is another edge.
fn source_targets(facts: &Collected) -> Vec<&Target> {
    let declared: BTreeSet<&str> = facts
        .imports
        .iter()
        .filter(|record| is_declared(record))
        .map(|record| record.fact_id().as_str())
        .collect();
    let targets = facts.head.imports.iter();
    targets
        .filter(|target| !declared.contains(target.import_id().as_str()))
        .collect()
}

fn edges(facts: &Collected) -> Vec<(String, String)> {
    let mut found: Vec<_> = facts
        .imports
        .iter()
        .filter(|record| !is_declared(record))
        .map(|r| {
            let data = r.payload().data();
            let specifier = data.specifier.clone().unwrap_or_default();
            (
                format!("{:?}", data.source_module.as_str()),
                format!("{specifier:?}"),
            )
        })
        .collect();
    found.sort();
    found
}

/// The reasons in text order: the gaps are in the order of their identities.
fn reasons(facts: &Collected) -> Vec<&str> {
    let mut found: Vec<&str> = facts.gaps.iter().map(|gap| gap.title.as_str()).collect();
    found.sort_unstable();
    found
}

#[test]
fn a_path_to_another_crate_of_the_workspace_is_a_local_edge_to_its_root_module() {
    let facts = workspace("use base::f;\nfn g() { base::f(); }");
    assert_eq!(reasons(&facts), Vec::<&str>::new());
    assert_eq!(source_targets(&facts).len(), 1);
    for import in &facts.imports {
        let data = import.payload().data();
        if data.target_module.as_str() == "ns.base_crate" {
            assert_eq!(data.target_package.as_str(), "ns.base_crate");
            assert_eq!(data.source_package.as_str(), "ns.app");
        }
    }
    for target in source_targets(&facts) {
        assert!(matches!(
            target,
            Target::Local { module, file, .. }
                if module.as_str() == "ns.base_crate" && file == "crates/base/src/lib.rs"
        ));
    }
}

#[test]
fn a_renamed_dependency_is_an_edge_to_the_package_and_a_local_item_is_not_an_edge() {
    let facts = workspace("use renamed::x;\nmod serde_json {}\nfn g() { serde_json::go(); }");
    let targets: Vec<_> = source_targets(&facts)
        .into_iter()
        .map(|target| match target {
            Target::External { package, .. } => format!("external {}", package.as_str()),
            other => format!("{other:?}"),
        })
        .collect();
    assert_eq!(targets, ["external other_crate"]);
}

#[test]
fn std_is_a_builtin_edge_and_one_path_gives_one_record() {
    let facts = workspace("use std::fs;\nfn g() { std::fs::read(\"x\"); std::fs::read(\"y\"); }");
    assert!(
        source_targets(&facts)
            .into_iter()
            .all(|t| matches!(t, Target::Builtin { .. }))
    );
    assert_eq!(
        edges(&facts),
        [
            ("\"ns.app\"".to_owned(), "\"std::fs\"".to_owned()),
            ("\"ns.app\"".to_owned(), "\"std::fs::read\"".to_owned()),
        ]
    );
}

#[test]
fn a_module_is_named_below_the_namespace_and_the_crate() {
    let facts = workspace("mod inner;");
    assert_eq!(
        reasons(&facts),
        ["Module file not found: mod inner in crates/app/src/lib.rs"]
    );
    let modules: Vec<_> = facts
        .head
        .files
        .iter()
        .filter(|f| !f.module.as_str().ends_with(".cargo_toml"))
        .map(|f| (f.module.as_str(), f.package.as_str()))
        .collect();
    assert_eq!(
        modules,
        [("ns.app", "ns.app"), ("ns.base_crate", "ns.base_crate")]
    );
}

#[test]
fn each_place_that_cannot_be_read_is_a_gap_with_its_line() {
    let facts = workspace("fn g() {\n    other::make!(a::b);\n}\n#[cfg(unix)]\nmod unix;");
    assert_eq!(
        reasons(&facts),
        [
            "A cfg condition gates a module: cfg(unix)",
            "Module file not found: mod unix in crates/app/src/lib.rs",
            "The macro make! holds a path that the scan cannot read",
            // #1371: the expansion of a macro of another crate is not read.
            "The macro other::make! is no macro_rules! of the workspace: the scan does not read its expansion",
        ]
    );
    let lines: BTreeSet<_> = facts
        .evidence
        .iter()
        .filter(|e| e.excerpt.contains("make!"))
        .map(|e| e.line)
        .collect();
    assert_eq!(lines, BTreeSet::from([2]));
    assert_eq!(
        facts.head.sections,
        ["imports", "symbols", "unknowns", "calls"]
    );
}

#[test]
fn a_module_file_below_the_walk_depth_is_a_named_gap_and_stays_selected() {
    let deep = vec!["d"; 130].join("/");
    let lib = format!("#[path = \"{deep}/x.rs\"]\nmod x;\n");
    let file = format!("crates/src/{deep}/x.rs");
    let facts = facts(&[
        ("crates/Cargo.toml", "[package]\nname = \"a\"\n"),
        ("crates/src/lib.rs", lib.as_str()),
        (file.as_str(), "pub fn f() {}"),
    ]);
    assert!(
        reasons(&facts)
            .iter()
            .any(|reason| reason.starts_with("Directory is deeper than the walk reads"))
    );
    assert!(facts.selected_files.contains(&file));
}

#[test]
fn a_file_in_no_module_tree_and_a_scan_root_that_is_no_directory_are_gaps() {
    let facts = facts(&[
        ("crates/Cargo.toml", "[package]\nname = \"a\"\n"),
        ("crates/src/lib.rs", ""),
        ("crates/src/orphan.rs", ""),
    ]);
    assert_eq!(
        reasons(&facts),
        ["Source file is in no module tree: crates/src/orphan.rs"]
    );
    assert_eq!(
        facts.selected_files,
        [
            "crates/Cargo.toml",
            "crates/src/lib.rs",
            "crates/src/orphan.rs"
        ]
    );
    assert_eq!((facts.head.files.len(), facts.files_read), (2, 2));
}

#[test]
fn two_runs_give_the_same_facts() {
    let first = workspace("use base::f;\nuse std::io;\nfn g() { serde_json::json!(1); }");
    let second = workspace("use base::f;\nuse std::io;\nfn g() { serde_json::json!(1); }");
    let (first, second) = (first.encode(Version::V17), second.encode(Version::V17));
    assert_eq!(first, second);
}

#[test]
fn a_declared_dependency_is_an_edge_of_its_crate_with_the_line_of_the_manifest() {
    let manifest = "[package]\nname = \"app\"\n[dependencies]\nbase = { workspace = true }\n\
        [dev_dependencies]\nserde_json = \"1\"\n[build-dependencies]\nrenamed = { package = \"other-crate\", version = \"1\" }\n\
        [target.'cfg(unix)'.dependencies]\nlibc = \"0.2\"\n";
    let facts = facts(&[
        ("crates/Cargo.toml", WORKSPACE),
        ("crates/base/Cargo.toml", BASE),
        ("crates/base/src/lib.rs", ""),
        ("crates/app/Cargo.toml", manifest),
        ("crates/app/src/lib.rs", "pub fn f() {}"),
    ]);
    let mut declared: Vec<(String, String, String)> = facts
        .imports
        .iter()
        .filter(|record| is_declared(record))
        .map(|record| {
            let data = record.payload().data();
            let evidence = &record.evidence_ids[0];
            let cited = facts
                .evidence
                .iter()
                .find(|e| e.id.as_str() == evidence.as_str());
            let cited = cited.expect("the evidence is cited");
            let at = format!("{}:{}", cited.file, cited.line);
            let specifier = data.specifier.clone().unwrap_or_default();
            (data.source_module.as_str().to_owned(), specifier, at)
        })
        .collect();
    declared.sort();
    let want = |specifier: &str, line: u32| {
        (
            "ns.app.cargo_toml".to_owned(),
            specifier.to_owned(),
            format!("crates/app/Cargo.toml:{line}"),
        )
    };
    let mut expected = vec![
        (
            "ns.base_crate.cargo_toml".to_owned(),
            "dependencies: serde_json".to_owned(),
            "crates/base/Cargo.toml:4".to_owned(),
        ),
        want("dependencies: base", 4),
        want("dev-dependencies: serde_json", 6),
        want("build-dependencies: renamed", 8),
        want("dependencies: libc", 10),
    ];
    expected.sort();
    assert_eq!(declared, expected);
    assert!(reasons(&facts).is_empty(), "{:?}", reasons(&facts));
}

#[test]
fn a_manifest_rejected_by_cargo_metadata_is_unknown() {
    let manifest = "[package\n";
    let facts = facts(&[("crates/Cargo.toml", manifest), ("crates/src/lib.rs", "")]);
    let gaps = reasons(&facts);
    assert!(
        gaps.iter()
            .any(|g| g.contains("Cargo metadata unavailable")),
        "expected Cargo metadata unavailable gap, got: {gaps:?}"
    );
}

/// One crate with each form of test code: a sibling file, a `path` file, an inline module that
/// holds a file, a `#[test]` function, the three test targets and a build script.
const TEST_FORMS: [(&str, &str); 11] = [
    (
        "crates/Cargo.toml",
        "[package]\nname = \"app\"\nbuild = \"build.rs\"\n[dev-dependencies]\nserde_json = \"1\"\n",
    ),
    (
        "crates/src/lib.rs",
        "mod prod_tests;\n#[cfg(test)] mod tests;\n#[cfg(test)] #[path = \"lib_cases.rs\"] mod cases;\n\
         #[cfg(test)] mod inline { mod deep; }\n#[test] fn alone() { let _ = serde_json::json!(1); }\n",
    ),
    ("crates/src/prod_tests.rs", "pub fn p() {}"),
    (
        "crates/src/tests.rs",
        "fn t() { let _ = serde_json::json!(1); }",
    ),
    (
        "crates/src/lib_cases.rs",
        "fn c() { let _ = serde_json::json!(2); }",
    ),
    ("crates/src/inline/deep.rs", "fn d() {}"),
    (
        "crates/tests/it.rs",
        "fn i() { let _ = serde_json::json!(3); }",
    ),
    ("crates/benches/b.rs", "fn b() {}"),
    ("crates/examples/e.rs", "fn e() {}"),
    ("crates/build.rs", "fn main() {}"),
    ("crates/src/unreached.rs", "fn u() {}"),
];

fn module_files(facts: &Collected) -> Vec<&str> {
    facts
        .head
        .files
        .iter()
        .map(|file| file.rel_path.as_str())
        .filter(|rel| rel.ends_with(".rs"))
        .collect()
}

#[test]
fn a_request_that_excludes_tests_has_no_test_file_and_no_gap_for_one() {
    let facts = run(&TEST_FORMS, true);
    assert_eq!(
        module_files(&facts),
        [
            "crates/build.rs",
            "crates/src/lib.rs",
            "crates/src/prod_tests.rs"
        ]
    );
    // The unreached file is a gap and stays selected: only test scope leaves.
    assert_eq!(
        facts.selected_files,
        [
            "crates/Cargo.toml",
            "crates/build.rs",
            "crates/src/lib.rs",
            "crates/src/prod_tests.rs",
            "crates/src/unreached.rs"
        ]
    );
    let reasons: Vec<&str> = facts.gaps.iter().map(|g| g.title.as_str()).collect();
    assert_eq!(reasons.len(), 1, "{reasons:?}");
    assert!(
        reasons[0].contains("crates/src/unreached.rs"),
        "{reasons:?}"
    );
    // No test code made an edge, and the dev-dependency is no declared edge.
    assert_eq!(facts.imports, []);
}

#[test]
fn a_request_that_keeps_test_targets_still_excludes_proven_test_only_modules() {
    let facts = run(&TEST_FORMS, false);
    assert_eq!(
        module_files(&facts),
        [
            "crates/benches/b.rs",
            "crates/build.rs",
            "crates/examples/e.rs",
            "crates/src/lib.rs",
            "crates/src/prod_tests.rs",
            "crates/tests/it.rs",
        ]
    );
    for excluded in [
        "crates/src/tests.rs",
        "crates/src/lib_cases.rs",
        "crates/src/inline/deep.rs",
    ] {
        assert!(!facts.selected_files.iter().any(|file| file == excluded));
        assert!(facts.gaps.iter().all(|gap| !gap.title.contains(excluded)));
    }
    let specifiers: Vec<String> = facts
        .imports
        .iter()
        .filter_map(|record| record.payload().data().specifier.clone())
        .collect();
    assert!(
        specifiers
            .iter()
            .any(|s| s == "dev-dependencies: serde_json")
    );
    assert_eq!(facts.imports.len(), 3);
}

#[test]
fn a_scope_with_only_test_files_is_a_gap() {
    let files = [
        ("crates/Cargo.toml", "[package]\nname = \"app\"\n"),
        ("crates/tests/it.rs", "fn i() {}"),
    ];
    let facts = run(&files, true);
    assert_eq!(module_files(&facts), Vec::<&str>::new());
    let reasons: Vec<&str> = facts.gaps.iter().map(|g| g.title.as_str()).collect();
    assert_eq!(reasons, [crate::test_scope::NO_PRODUCTION_SOURCE]);
}

#[test]
fn a_production_target_in_a_test_directory_is_a_gap_and_never_silent() {
    let files = [
        (
            "crates/Cargo.toml",
            "[package]\nname = \"app\"\n[[bin]]\nname = \"x\"\npath = \"tests/x.rs\"\n",
        ),
        ("crates/src/lib.rs", "mod helper;"),
        ("crates/src/helper.rs", ""),
        ("crates/tests/x.rs", "fn main() {}"),
    ];
    let facts = run(&files, true);
    assert_eq!(
        module_files(&facts),
        ["crates/src/helper.rs", "crates/src/lib.rs"]
    );
    let reasons: Vec<&str> = facts.gaps.iter().map(|g| g.title.as_str()).collect();
    assert_eq!(reasons.len(), 1, "{reasons:?}");
    assert!(reasons[0].contains("crates/tests/x.rs"), "{reasons:?}");
    // Without the flag the target is a module as before.
    assert_eq!(module_files(&run(&files, false)).len(), 3);
}

#[test]
fn a_production_module_file_in_a_test_directory_is_a_gap() {
    let files = [
        ("crates/Cargo.toml", "[package]\nname = \"app\"\n"),
        ("crates/src/lib.rs", "mod helpers;"),
        ("crates/src/helpers/mod.rs", "mod tests;"),
        ("crates/src/helpers/tests/mod.rs", ""),
    ];
    let facts = run(&files, true);
    let reasons: Vec<&str> = facts.gaps.iter().map(|g| g.title.as_str()).collect();
    assert_eq!(reasons.len(), 1, "{reasons:?}");
    assert!(reasons[0].contains("helpers/tests/mod.rs"), "{reasons:?}");
}

/// Counter-example for Condition (c): `NotProvided` on a valid crate emits UNKNOWN and stays incomplete.
#[test]
fn not_provided_cargo_metadata_emits_unknown_gap_and_stays_incomplete() {
    let facts = collect_fixture(
        &[
            (
                "crates/Cargo.toml",
                "[package]\nname = \"valid\"\nversion = \"0.1.0\"\n",
            ),
            ("crates/src/lib.rs", "pub fn ok() {}\n"),
        ],
        false,
        false,
    );
    assert!(
        reasons(&facts)
            .iter()
            .any(|g| g.contains("Cargo metadata was not provided"))
    );
    assert!(!facts.written_sites.as_ref().is_some_and(|w| w.complete));
}

/// Regression (#3290): single-line Rust call witness with 450 leading spaces before `target();`
/// and a single-line signature over 400 characters must keep exact `Evidence::at` text and pass
/// producer-to-admission `claims::check` validation.
#[test]
fn long_single_line_call_and_signature_pass_claims_check() {
    let spaces = " ".repeat(450);
    let params: Vec<_> = (0..55).map(|i| format!("p{i}: i32")).collect();
    let long_sig = format!("pub fn long_sig({}) -> i32 {{ 0 }}", params.join(", "));
    assert!(long_sig.len() > 400 && long_sig.len() <= 4096);
    let source = format!(
        "pub fn target() {{}}\n\
         {long_sig}\n\
         pub fn caller() {{ {spaces}target(); }}\n"
    );
    let files = [
        (
            "crates/Cargo.toml",
            "[package]\nname = \"long\"\nversion = \"0.1.0\"\n",
        ),
        ("crates/src/lib.rs", source.as_str()),
    ];
    let root = Tree::new(&files);
    let request = RustRequest {
        protocol_version: Version::V17,
        source: SourceInput {
            root: root.path(),
            git_head: "a".repeat(40),
            dirty: Dirty::Known(false),
        },
        scope: Scope {
            roots: vec!["crates".to_owned()],
            namespace: "ns".to_owned(),
            exclude_test_sources: Some(false),
        },
        resolver: RustSettings {
            cargo_metadata: crate::test_cargo::state_for(&root.path(), &["crates".to_owned()]),
            ..RustSettings::default()
        },
    };
    let reply = collect(
        &request,
        Provenance::native(Profile::Rust, ("1", "d"), ("1.88.0", "1.88")),
        None,
        None,
        &[],
    )
    .typed(Version::V17)
    .expect("typed");
    let call_line = format!("pub fn caller() {{ {spaces}target(); }}");
    assert!(
        reply.facts.evidence.iter().any(|e| e.excerpt == call_line),
        "exact 450-space call line witness was truncated"
    );
    assert!(
        reply
            .facts
            .evidence
            .iter()
            .any(|e| e.excerpt.len() > 400 && e.excerpt.contains("p54: i32")),
        "exact >400-char Rust signature span was truncated"
    );
    crate::claims::check(
        &reply.facts,
        Some(crate::claims::LiveScan {
            root: &root.path(),
            exclude_tests: false,
            code_index: false,
        }),
    )
    .expect("claims::check must accept exact long single-line Rust witnesses");
}

#[test]
fn claims_check_rejects_truncated_rust_call_witness() {
    let spaces = " ".repeat(450);
    let source = format!("pub fn target() {{}}\npub fn caller() {{ {spaces}target(); }}\n");
    let files = [
        (
            "crates/Cargo.toml",
            "[package]\nname = \"trunc\"\nversion = \"0.1.0\"\n",
        ),
        ("crates/src/lib.rs", source.as_str()),
    ];
    let root = Tree::new(&files);
    let request = RustRequest {
        protocol_version: Version::V17,
        source: SourceInput {
            root: root.path(),
            git_head: "a".repeat(40),
            dirty: Dirty::Known(false),
        },
        scope: Scope {
            roots: vec!["crates".to_owned()],
            namespace: "ns".to_owned(),
            exclude_test_sources: Some(false),
        },
        resolver: RustSettings {
            cargo_metadata: crate::test_cargo::state_for(&root.path(), &["crates".to_owned()]),
            ..RustSettings::default()
        },
    };
    let mut reply = collect(
        &request,
        Provenance::native(Profile::Rust, ("1", "d"), ("1.88.0", "1.88")),
        None,
        None,
        &[],
    )
    .typed(Version::V17)
    .expect("typed");
    let call_line = format!("pub fn caller() {{ {spaces}target(); }}");
    let target = reply
        .facts
        .evidence
        .iter_mut()
        .find(|e| e.excerpt == call_line)
        .expect("exact call line witness");
    target.excerpt = target.excerpt.chars().take(400).collect();
    let err = crate::claims::check(
        &reply.facts,
        Some(crate::claims::LiveScan {
            root: &root.path(),
            exclude_tests: false,
            code_index: false,
        }),
    )
    .expect_err("truncated Rust call witness must fail claims::check");
    assert!(!err.is_empty());
}
