// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: the host refuses a reply that selects a file in a test directory.

use super::*;
use archkeel_facts::envelope::{Dirty, Profile, Provenance};
use archkeel_facts::protocol::Version;
use archkeel_facts::request::{RustRequest, RustSettings, Scope, SourceInput};
use archkeel_facts::type_reach::{FactsRefusal, RefusalCause};
use archkeel_source::test_tree::Tree;
use std::collections::BTreeMap;

fn survey(
    manifest: &str,
    production: bool,
    index: bool,
    evidence: crate::type_reach::Announced,
) -> crate::reply::Collected {
    let tree = Tree::new(&[
        ("crates/a/Cargo.toml", manifest),
        (
            "crates/a/src/lib.rs",
            "#[cfg(feature = \"probe\")] mod probe;\n#[path = \".nested/extra.rs\"] mod extra;",
        ),
        ("crates/a/src/.nested/extra.rs", ""),
        ("crates/a/src/probe.rs", "pub fn f() {}"),
        ("crates/out/Cargo.toml", "[package]\nname = \"outside\"\n"),
        ("crates/out/src/lib.rs", ""),
    ]);
    let request = RustRequest {
        protocol_version: Version::V17,
        source: SourceInput {
            root: tree.path(),
            git_head: "a".repeat(40),
            dirty: Dirty::Known(false),
        },
        scope: Scope {
            roots: vec!["crates".to_owned()],
            namespace: "ns".to_owned(),
            exclude_test_sources: Some(production),
        },
        resolver: RustSettings {
            code_index: index,
            analyzer: None,
            cargo_metadata: crate::test_cargo::state_for(&tree.path(), &["crates".to_owned()]),
        },
    };
    let members = WorkspaceMembers {
        roots: request.scope.roots.clone(),
        dirs: BTreeSet::from(["crates/a".to_owned()]),
        names: BTreeSet::from(["app".to_owned()]),
        held: BTreeSet::new(),
        test_features: BTreeMap::from([(
            "crates/a".to_owned(),
            BTreeSet::from(["probe".to_owned()]),
        )]),
        test_targets: BTreeMap::new(),
    };
    let provenance = Provenance::native(Profile::Rust, ("1", "d"), ("1.88.0", "1.88"));
    crate::collect::collect_with(&request, provenance, Some(Ok(members)), |_, listed| {
        let claimed = listed
            .iter()
            .any(|file| file == "crates/a/src/.nested/extra.rs");
        assert_eq!(claimed, index);
        evidence
    })
}

const APP: &str = "[package]\nname = \"app\"\n[features]\nprobe = []\n[package.metadata.archkeel]\ntest-features = [\"probe\"]\n";

#[test]
fn feature_scope_requires_accepted_debug_receipts_before_the_walk() {
    let selected = |facts: &crate::reply::Collected| {
        facts
            .selected_files
            .iter()
            .any(|file| file == "crates/a/src/probe.rs")
    };
    let missing = |facts: &crate::reply::Collected| {
        facts
            .gaps
            .iter()
            .any(|gap| gap.title.contains("test-features"))
    };
    let refused = FactsRefusal::new(RefusalCause::CargoCheckFailed, "debug check failed");
    for evidence in [None, Some(Err(refused))] {
        let facts = survey(APP, true, false, evidence);
        assert!(selected(&facts) && missing(&facts));
    }
    let accepted = || {
        Some(Ok((
            vec![crate::type_reach_facts::Facts::default()],
            "host".to_owned(),
        )))
    };
    let production = survey(APP, true, false, accepted());
    assert!(!selected(&production) && !missing(&production));
    let navigation = survey(APP, true, true, accepted());
    assert!(selected(&navigation) && !missing(&navigation));
}

#[test]
fn production_skips_foreign_dev_edges_but_keeps_normal_and_build_edges() {
    let manifest = format!("{APP}[dev-dependencies]\noutside = {{ path = \"../out\" }}\n");
    let held = |manifest: &str, production, index| {
        survey(manifest, production, index, None)
            .gaps
            .iter()
            .any(|gap| gap.title.contains("a crate that is no workspace member"))
    };
    assert!(!held(&manifest, true, false));
    assert!(held(&manifest, false, false));
    assert!(held(&manifest, true, true));
    for section in ["dependencies", "build-dependencies"] {
        let mixed = format!("{manifest}[{section}]\noutside = {{ path = \"../out\" }}\n");
        assert!(held(&mixed, true, false), "{section}");
    }
}

#[test]
fn a_test_bench_or_example_directory_is_test_scope() {
    for rel in [
        "a/tests/it.rs",
        "tests/common/mod.rs",
        "x/benches/b.rs",
        "examples/e.rs",
        "src/__tests__/m.rs",
        "./test/m.rs",
    ] {
        assert!(in_test_directory(rel), "{rel}");
    }
}

#[test]
fn a_file_name_alone_is_no_test_scope() {
    for rel in [
        "src/lib.rs",
        "src/walk_tests.rs",
        "src/tests.rs",
        "tests",
        "a/examples",
    ] {
        assert!(!in_test_directory(rel), "{rel}");
    }
}

const TEST_CRATE: [(&str, &str); 5] = [
    (
        "crates/Cargo.toml",
        "[package]\nname = \"a\"\n[dependencies]\nserde_json = \"1\"\n",
    ),
    ("crates/src/lib.rs", "pub fn f() {}"),
    (
        "crates/tests/it/main.rs",
        "mod helper;\nuse serde_json::Value;",
    ),
    ("crates/tests/it/helper.rs", "use serde_json::Map;"),
    ("crates/benches/b.rs", "use serde_json::Number;"),
];

fn modules_of(facts: &crate::reply::Collected) -> Vec<&str> {
    facts.head.files.iter().map(|f| f.module.as_str()).collect()
}

#[test]
fn an_integration_test_target_is_a_crate_root_with_its_modules_and_edges() {
    let facts = crate::collect::tests::run(&TEST_CRATE, false);
    assert!(facts.gaps.is_empty(), "{:?}", facts.gaps);
    let modules = modules_of(&facts);
    for expected in ["ns.a.test_it", "ns.a.test_it.helper", "ns.a.bench_b"] {
        assert!(modules.contains(&expected), "{expected} in {modules:?}");
    }
    let sources: BTreeSet<&str> = facts
        .imports
        .iter()
        .map(|record| record.payload().data().source_module.as_str())
        .collect();
    assert!(sources.contains("ns.a.test_it.helper"), "{sources:?}");
    assert!(sources.contains("ns.a.bench_b"), "{sources:?}");
}

#[test]
fn an_excluded_test_target_leaves_no_gap_and_no_module() {
    let facts = crate::collect::tests::run(&TEST_CRATE, true);
    assert!(facts.gaps.is_empty(), "{:?}", facts.gaps);
    assert_eq!(modules_of(&facts), ["ns.a.cargo_toml", "ns.a"]);
}

#[test]
fn suffix_collision_between_workspace_roots_does_not_share_a_lock_file() {
    use archkeel_facts::cargo::{
        CargoEdition, CargoLockFile, CargoLockPackage, CargoMetadataSnapshot, CargoMetadataState,
        CargoPackage, CargoTarget, CargoTargetKind, CargoWorkspace,
    };
    let tree = Tree::new(&[
        (
            "crates/a/Cargo.toml",
            "[package]\nname = \"a\"\nversion = \"0.1.0\"\n",
        ),
        ("crates/a/src/lib.rs", "pub fn f() {}\n"),
    ]);
    let mut source = archkeel_source::SourceTree::new(&tree.path());
    let state = CargoMetadataState::Available(CargoMetadataSnapshot {
        workspaces: vec![CargoWorkspace {
            root_dir: "/repo/other_crates/a".to_owned(),
            rel_dir: Some("other_crates/a".to_owned()),
            workspace_members: vec!["a".to_owned()],
            packages: vec![CargoPackage {
                id: "a".to_owned(),
                name: "a".to_owned(),
                version: "0.1.0".to_owned(),
                edition: CargoEdition::Rust2021,
                manifest_path: "/repo/crates/a/Cargo.toml".to_owned(),
                dir: Some("crates/a".to_owned()),
                targets: vec![CargoTarget {
                    name: "a".to_owned(),
                    kinds: vec![CargoTargetKind::Lib],
                    proc_macro: false,
                    src_path: "/repo/crates/a/src/lib.rs".to_owned(),
                    rel_path: Some("crates/a/src/lib.rs".to_owned()),
                }],
                ..CargoPackage::default()
            }],
        }],
        lock_files: vec![CargoLockFile {
            dir: "crates/a".to_owned(),
            supported_version: true,
            packages: vec![CargoLockPackage {
                name: "a".to_owned(),
                version: "0.1.0".to_owned(),
                source: None,
                checksum: None,
                dependencies: vec!["serde".to_owned()],
            }],
        }],
        ..CargoMetadataSnapshot::default()
    });
    let files = vec![
        "crates/a/Cargo.toml".to_owned(),
        "crates/a/src/lib.rs".to_owned(),
    ];
    let ws = crate::workspace::from_cargo(&state, &mut source, &files, "ns");
    assert_eq!(ws.crates.len(), 1);
    assert!(!ws.crates[0].registry.has_packages());
}

#[test]
fn unlisted_cargo_toml_in_files_emits_a_named_gap() {
    let tree = Tree::new(&[
        (
            "crates/Cargo.toml",
            "[package]\nname = \"a\"\nversion = \"0.1.0\"\n",
        ),
        ("crates/src/lib.rs", "pub fn f() {}\n"),
        (
            "crates/ghost/Cargo.toml",
            "[package]\nname = \"ghost\"\nversion = \"0.1.0\"\n",
        ),
        ("crates/ghost/src/lib.rs", "pub fn g() {}\n"),
    ]);
    let mut state = crate::test_cargo::state_for(&tree.path(), &["crates".to_owned()]);
    if let archkeel_facts::cargo::CargoMetadataState::Available(snapshot) = &mut state {
        snapshot
            .workspaces
            .retain(|ws| ws.rel_dir.as_deref() != Some("crates/ghost"));
        for ws in &mut snapshot.workspaces {
            ws.packages.retain(|pkg| pkg.name != "ghost");
            ws.workspace_members.retain(|id| !id.contains("ghost"));
        }
    }
    let empty_members = WorkspaceMembers {
        roots: vec!["crates".to_owned()],
        dirs: BTreeSet::from(["crates".to_owned()]),
        names: BTreeSet::from(["a".to_owned()]),
        held: BTreeSet::new(),
        test_features: BTreeMap::new(),
        test_targets: BTreeMap::new(),
    };
    let request = RustRequest {
        protocol_version: Version::V17,
        source: SourceInput {
            root: tree.path(),
            git_head: "a".repeat(40),
            dirty: Dirty::Known(false),
        },
        scope: Scope {
            roots: vec!["crates".to_owned()],
            namespace: "ns".to_owned(),
            exclude_test_sources: Some(false),
        },
        resolver: RustSettings {
            cargo_metadata: state,
            ..RustSettings::default()
        },
    };
    let provenance = Provenance::native(Profile::Rust, ("1", "d"), ("1.88.0", "1.88"));
    let facts = crate::collect::collect(&request, provenance, None, Some(Ok(empty_members)), &[]);
    assert!(facts
        .selected_files
        .iter()
        .any(|path| path == "crates/ghost/src/lib.rs"));
    assert!(!facts
        .written_sites
        .as_ref()
        .is_some_and(|sites| sites.complete));
    assert!(
        facts
            .gaps
            .iter()
            .any(|g| g.title.contains("crates/ghost/Cargo.toml")
                && g.title.contains("Cargo metadata did not describe it")),
        "expected gap for unlisted Cargo.toml, got: {:?}",
        facts.gaps.iter().map(|g| &g.title).collect::<Vec<_>>()
    );
}

#[test]
fn cargo_version_is_preserved_in_reply_provenance() {
    use archkeel_facts::cargo::{CargoMetadataSnapshot, CargoMetadataState};
    let tree = Tree::new(&[("src/lib.rs", "")]);
    let mut request = RustRequest {
        protocol_version: Version::V17,
        source: SourceInput {
            root: tree.path(),
            git_head: "a".repeat(40),
            dirty: Dirty::Known(false),
        },
        scope: Scope {
            roots: vec!["src".to_owned()],
            namespace: "ns".to_owned(),
            exclude_test_sources: Some(false),
        },
        resolver: RustSettings {
            code_index: false,
            analyzer: None,
            cargo_metadata: CargoMetadataState::NotProvided,
        },
    };
    for version in [Some("cargo 1.88.0".to_owned()), None] {
        request.resolver.cargo_metadata = CargoMetadataState::Available(CargoMetadataSnapshot {
            cargo_version: version.clone(),
            ..Default::default()
        });
        let provenance = Provenance::native(Profile::Rust, ("1", "d"), ("1.88.0", "1.88"));
        let result = crate::collect::collect_with(&request, provenance, None, |_, _| None);
        assert_eq!(result.head.provenance.runtime.target_description, version);
    }
}

#[test]
fn target_outside_repository_keeps_written_sites_incomplete() -> Result<(), &'static str> {
    use archkeel_facts::cargo::CargoMetadataState;
    let tree = Tree::new(&[
        (
            "Cargo.toml",
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
        ),
        ("src/lib.rs", "pub fn f() {}"),
    ]);
    let mut cargo = crate::test_cargo::state_for(&tree.path(), &[".".to_owned()]);
    let CargoMetadataState::Available(snapshot) = &mut cargo else {
        return Err("expected Cargo metadata");
    };
    snapshot.workspaces[0].packages[0].targets[0].rel_path = None;
    let request = RustRequest {
        protocol_version: Version::V17,
        source: SourceInput {
            root: tree.path(),
            git_head: "a".repeat(40),
            dirty: Dirty::Known(false),
        },
        scope: Scope {
            roots: vec![".".to_owned()],
            namespace: "ns".to_owned(),
            exclude_test_sources: Some(false),
        },
        resolver: RustSettings {
            cargo_metadata: cargo,
            ..RustSettings::default()
        },
    };
    let provenance = Provenance::native(Profile::Rust, ("1", "d"), ("1.88.0", "1.88"));
    let result = crate::collect::collect(&request, provenance, None, None, &[]);
    assert!(!result.written_sites.unwrap().complete);
    assert!(result.gaps.iter().any(|gap| gap
        .title
        .contains("target that cannot be mapped to the repository")));
    Ok(())
}
