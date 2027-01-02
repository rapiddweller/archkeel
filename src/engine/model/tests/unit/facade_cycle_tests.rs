// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Deterministic facade re-export cycle resolution controls:
//! - Positive control: idiomatic module facade (`lib.rs` re-exporting `child::Type`, sibling
//!   importing `crate::Type`, or parent/child split with `pub use`) has NO cycle.
//! - Negative control 1: genuine mutual semantic dependency between two modules (direct or routed
//!   through a facade) IS detected as a cycle.
//! - Negative control 2: genuine semantic cycle involving a parent module (`lib.rs` defines a
//!   function called by `child`, AND `lib.rs` calls a function defined in `child`) IS detected.

use archkeel_facts::data::ImportData;
use archkeel_facts::door::{Configuration, Site, Use, WrittenSites};
use archkeel_facts::envelope::{Evidence, FileFact};
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName, PackageName};
use archkeel_facts::sections::{ImportFact, Section};

use crate::cycles::{from_imports, Cycle};
use crate::edges::{Level, StaticFacades};
use crate::graph::DoorInventory;
use crate::imports::Import;
use crate::modules::tables;
use crate::settings::Settings;
use crate::topology::tests::{file, import};

fn settings() -> Settings {
    Settings::new(
        "native".to_owned(),
        Some(archkeel_facts::envelope::Profile::Rust.analysis_capabilities()),
        Vec::new(),
    )
}

fn module_cycles(files: &[FileFact], imports: &[Import]) -> Vec<Vec<String>> {
    let (modules, packages) = tables(files).expect("module tables");
    from_imports(
        &modules,
        &packages,
        imports,
        &settings(),
        StaticFacades::Uniform(true),
    )
    .into_iter()
    .filter(|cycle| cycle.level() == Level::Module)
    .map(|cycle: Cycle| cycle.members().to_vec())
    .collect()
}

fn reexport(id: &str, source: &str, target: &str, symbol: &str) -> Import {
    let mut imp = import(id, source, target);
    imp.symbol = Some(symbol.to_owned());
    imp.reexport = true;
    imp
}

fn via_facade(
    id: &str,
    source: &str,
    facade: &str,
    symbol: &str,
    owner: &str,
    complete: bool,
) -> Import {
    let mut imp = import(id, source, facade);
    imp.symbol = Some(symbol.to_owned());
    imp.published.chain = vec![format!("{owner}.{symbol}")];
    imp.published.complete = complete;
    imp
}

fn crate_files() -> Vec<FileFact> {
    vec![
        file("native.pkg", "native.pkg"),
        file("native.pkg.child", "native.pkg"),
        file("native.pkg.sibling", "native.pkg"),
    ]
}

#[test]
fn positive_control_idiomatic_facade_and_sibling_reexport_use_has_no_cycle() {
    // lib.rs (`native.pkg`) re-exports `child::Type` and calls `sibling::run`.
    // `sibling` imports `crate::Type` (authoritative owner `native.pkg.child`).
    // `child` has no dependency back on `sibling` or `lib.rs`.
    let imports = [
        reexport("I1", "native.pkg", "native.pkg.child", "Type"),
        import("I2", "native.pkg", "native.pkg.sibling"),
        via_facade(
            "I3",
            "native.pkg.sibling",
            "native.pkg",
            "Type",
            "native.pkg.child",
            true,
        ),
    ];
    assert!(module_cycles(&crate_files(), &imports).is_empty());
}

#[test]
fn positive_control_parent_reexporting_child_while_child_uses_parent_type_has_no_cycle() {
    // The parent exposes the child type as part of its public API.
    let files = [
        file("native.pkg.graph", "native.pkg"),
        file("native.pkg.graph.profiles", "native.pkg"),
    ];
    let imports = [
        reexport(
            "I1",
            "native.pkg.graph",
            "native.pkg.graph.profiles",
            "Authority",
        ),
        import("I2", "native.pkg.graph.profiles", "native.pkg.graph"),
    ];
    assert!(module_cycles(&files, &imports).is_empty());
}

#[test]
fn negative_control_1_genuine_mutual_semantic_dependency_is_detected() {
    let imports = [
        import("I1", "native.pkg.child", "native.pkg.sibling"),
        import("I2", "native.pkg.sibling", "native.pkg.child"),
    ];
    assert_eq!(
        module_cycles(&crate_files(), &imports),
        vec![vec![
            "native.pkg.child".to_owned(),
            "native.pkg.sibling".to_owned()
        ]]
    );
}

#[test]
fn negative_control_1_mutual_dependency_routed_through_facade_is_still_detected() {
    // `lib.rs` re-exports both `child::A` and `sibling::B`.
    // `child` imports `crate::B` (-> `sibling`) and `sibling` imports `crate::A` (-> `child`).
    let imports = [
        reexport("I1", "native.pkg", "native.pkg.child", "A"),
        reexport("I2", "native.pkg", "native.pkg.sibling", "B"),
        via_facade(
            "I3",
            "native.pkg.child",
            "native.pkg",
            "B",
            "native.pkg.sibling",
            true,
        ),
        via_facade(
            "I4",
            "native.pkg.sibling",
            "native.pkg",
            "A",
            "native.pkg.child",
            true,
        ),
    ];
    assert_eq!(
        module_cycles(&crate_files(), &imports),
        vec![vec![
            "native.pkg.child".to_owned(),
            "native.pkg.sibling".to_owned()
        ]]
    );
}

#[test]
fn negative_control_2_genuine_semantic_cycle_involving_parent_module_is_detected() {
    // `lib.rs` defines `parent_fn` called by `child` (direct, not a re-export),
    // AND `lib.rs` calls `child::child_fn` (non-reexport semantic call), even alongside
    // an unrelated `pub use child::Type;` in `lib.rs`.
    let imports = [
        reexport("I1", "native.pkg", "native.pkg.child", "Type"),
        import("I2", "native.pkg", "native.pkg.child"),
        import("I3", "native.pkg.child", "native.pkg"),
    ];
    assert_eq!(
        module_cycles(&crate_files(), &imports),
        vec![vec!["native.pkg".to_owned(), "native.pkg.child".to_owned()]]
    );
}

#[test]
fn fail_closed_on_incomplete_route_and_cross_package_reexport() {
    // Incomplete re-export route must NOT redirect away from the facade.
    let incomplete = [
        import("I1", "native.pkg", "native.pkg.sibling"),
        via_facade(
            "I2",
            "native.pkg.sibling",
            "native.pkg",
            "Type",
            "native.pkg.child",
            false,
        ),
    ];
    assert_eq!(
        module_cycles(&crate_files(), &incomplete),
        vec![vec![
            "native.pkg".to_owned(),
            "native.pkg.sibling".to_owned()
        ]]
    );

    // Cross-crate/sibling re-export (`native.a` re-exporting `native.b`) is NOT module containment.
    let cross_files = [file("native.a", "native.a"), file("native.b", "native.b")];
    let cross = [
        reexport("I1", "native.a", "native.b", "Shared"),
        import("I2", "native.b", "native.a"),
    ];
    assert_eq!(
        module_cycles(&cross_files, &cross),
        vec![vec!["native.a".to_owned(), "native.b".to_owned()]]
    );
}

fn evd(id: &str, file: &str, line: i64, column: i64, excerpt: &str) -> Evidence {
    Evidence {
        id: EvidenceId::new(id),
        file: file.to_owned(),
        line,
        end_line: line,
        column,
        excerpt: excerpt.to_owned(),
    }
}

fn entry_site(source: &str, evidence: &str, used: Use) -> Site {
    Site {
        source: source.to_owned(),
        target_kind: None,
        other_crate: false,
        evidence: evidence.to_owned(),
        identity: None,
        used,
    }
}

fn written_sites_fixture() -> (archkeel_facts::envelope::Facts, WrittenSites) {
    let mut facts = crate::edges::tests::golden().expect("golden reply").facts;
    facts.files = crate_files();
    facts.evidence = vec![
        evd(
            "EVD-pub-use",
            "pkg/src/lib.rs",
            10,
            16,
            "pub use child::Type;",
        ),
        evd("EVD-lib-call", "pkg/src/lib.rs", 25, 5, "child::helper()"),
        evd(
            "EVD-sib-use",
            "pkg/src/sibling.rs",
            4,
            12,
            "use crate::Type;",
        ),
        evd(
            "EVD-child-call",
            "pkg/src/child.rs",
            8,
            5,
            "crate::parent_fn()",
        ),
    ];
    let mut reexport_data = ImportData::statement();
    reexport_data.source_module = ModuleName::new("native.pkg");
    reexport_data.source_package = PackageName::new("native.pkg");
    reexport_data.target_module = ModuleName::new("native.pkg.child");
    reexport_data.target_package = PackageName::new("native.pkg");
    reexport_data.symbol = Some("Type".to_owned());
    reexport_data.reexport = true;
    let mut reexport_record = facts
        .sections
        .iter()
        .find_map(|section| match section {
            Section::Imports(records) => records.first().cloned(),
            _ => None,
        })
        .expect("template import record");
    reexport_record.id = FactId::new("IMP-reexport");
    reexport_record.title = "native.pkg -> native.pkg.child".to_owned();
    reexport_record.subjects = vec!["native.pkg".to_owned()];
    reexport_record.evidence_ids = vec![EvidenceId::new("EVD-pub-use")];
    reexport_record.data = ImportFact::Reexport(reexport_data);
    facts.sections = vec![Section::Imports(vec![reexport_record])];

    let facade_sites = WrittenSites {
        complete: true,
        configurations: vec![Configuration {
            sites: vec![
                entry_site(
                    "native.pkg",
                    "EVD-pub-use",
                    Use::Entry {
                        module: "native.pkg.child".to_owned(),
                        name: Some("Type".to_owned()),
                        identity: "type-id".to_owned(),
                        prefix: false,
                        origin: None,
                    },
                ),
                entry_site(
                    "native.pkg",
                    "EVD-pub-use",
                    Use::Publication {
                        name: "Type".to_owned(),
                    },
                ),
                entry_site(
                    "native.pkg.sibling",
                    "EVD-sib-use",
                    Use::Entry {
                        module: "native.pkg".to_owned(),
                        name: Some("Type".to_owned()),
                        identity: "type-id".to_owned(),
                        prefix: false,
                        origin: Some(("native.pkg.child".to_owned(), "Type".to_owned())),
                    },
                ),
            ],
            ..Configuration::default()
        }],
        ..WrittenSites::default()
    };
    (facts, facade_sites)
}

#[test]
fn rust_written_sites_project_reexports_deterministically_for_cycle_resolution() {
    let (facts, mut sites) = written_sites_fixture();
    let evidence: std::collections::HashMap<&str, &archkeel_facts::envelope::Evidence> = facts
        .evidence
        .iter()
        .map(|site| (site.id.as_str(), site))
        .collect();
    let mut projected = Vec::new();
    DoorInventory::read(&sites).project(&facts, &evidence, &mut projected);
    assert!(projected[0].is_reexport());
    assert!(!projected[1].is_reexport());
    assert!(module_cycles(&facts.files, &projected).is_empty());

    // Negative control 2 via WrittenSites: add genuine `lib.rs` -> `child::helper()` AND
    // `child` -> `crate::parent_fn()` (origin: None).
    sites.configurations[0].sites.push(Site {
        source: "native.pkg".to_owned(),
        target_kind: None,
        other_crate: false,
        evidence: "EVD-lib-call".to_owned(),
        identity: None,
        used: Use::Entry {
            module: "native.pkg.child".to_owned(),
            name: Some("helper".to_owned()),
            identity: "fn-helper".to_owned(),
            prefix: false,
            origin: None,
        },
    });
    sites.configurations[0].sites.push(Site {
        source: "native.pkg.child".to_owned(),
        target_kind: None,
        other_crate: false,
        evidence: "EVD-child-call".to_owned(),
        identity: None,
        used: Use::Entry {
            module: "native.pkg".to_owned(),
            name: Some("parent_fn".to_owned()),
            identity: "fn-parent".to_owned(),
            prefix: false,
            origin: None,
        },
    });
    let mut cyclic_projected = Vec::new();
    DoorInventory::read(&sites).project(&facts, &evidence, &mut cyclic_projected);
    assert_eq!(
        module_cycles(&facts.files, &cyclic_projected),
        vec![vec!["native.pkg".to_owned(), "native.pkg.child".to_owned()]]
    );
}

#[test]
fn non_rust_parent_child_reexport_cycle_is_never_omitted() {
    // In Python (`src/app/__init__.py` importing `app.child`), a re-export executes the submodule
    // at runtime and MUST still be detected as a cycle (no false PASS).
    let files = vec![file("app", "app"), file("app.child", "app")];
    let mut parent_to_child = reexport("i1", "app", "app.child", "child");
    parent_to_child.published.chain = vec!["app.child.child".to_owned()];
    parent_to_child.published.complete = true;
    let imports = vec![parent_to_child, import("i2", "app.child", "app")];
    let (modules, packages) = tables(&files).expect("module tables");
    let py_settings = Settings::new(
        "app".to_owned(),
        Some(archkeel_facts::envelope::Profile::Python.analysis_capabilities()),
        Vec::new(),
    );
    let found: Vec<Vec<String>> = from_imports(
        &modules,
        &packages,
        &imports,
        &py_settings,
        StaticFacades::Uniform(false),
    )
    .into_iter()
    .filter(|cycle| cycle.level() == Level::Module)
    .map(|cycle| cycle.members().to_vec())
    .collect();
    assert_eq!(found, vec![vec!["app".to_owned(), "app.child".to_owned()]]);
}

#[test]
fn a_mixed_profile_applies_facade_resolution_to_its_selected_sources() {
    let files = vec![file("app", "app"), file("app.child", "app")];
    let mut parent_to_child = reexport("i1", "app", "app.child", "child");
    parent_to_child.published.chain = vec!["app.child.child".to_owned()];
    parent_to_child.published.complete = true;
    let imports = vec![parent_to_child, import("i2", "app.child", "app")];
    let (modules, packages) = tables(&files).expect("module tables");

    for (facade, has_cycle) in [("app", false), ("app.child", true)] {
        let selections = std::collections::HashSet::from([facade]);
        let cycles = from_imports(
            &modules,
            &packages,
            &imports,
            &settings(),
            StaticFacades::Selected(&selections),
        );
        assert_eq!(
            cycles.iter().any(|cycle| cycle.level() == Level::Module),
            has_cycle,
        );
    }
}
