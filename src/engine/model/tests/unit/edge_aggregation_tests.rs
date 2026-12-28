// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Aggregate imports into module and package edges in slice S2.

use archkeel_facts::envelope::FileFact;
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName, PackageName};

use crate::edges::{both, Edge, Level};
use crate::imports::{Import, Published, Resolved};

fn import(id: &str, from: (&str, &str), to: (&str, &str), type_checking: bool) -> Import {
    Import {
        origin_part: None,
        published: Published {
            complete: true,
            ..Published::default()
        },
        id: id.to_owned(),
        declared: false,
        source_module: from.0.to_owned(),
        target_module: to.0.to_owned(),
        source_package: from.1.to_owned(),
        target_package: to.1.to_owned(),
        under_type_checking: type_checking,
        symbol: None,
        symbols_known: true,
        inferred_receiver: false,
        call_form: false,
        relative: false,
        resolved: Resolved::Local,
        evidence: Vec::new(),
        call_by_name: false,
        unbound_type: false,
        selected_impl: false,
        naming: crate::imports::Naming::one_form(),
        reexport: false,
    }
}

fn file(module: &str, package: &str) -> FileFact {
    FileFact {
        id: FactId::new(format!("FILE-{module}")),
        rel_path: format!("{module}.ts"),
        module: ModuleName::new(module),
        package: PackageName::new(package),
        all_exports: Vec::new(),
        all_literal: false,
        publication: None,
        compatibility_logic_free: false,
        stable_bindings: Vec::new(),
        unrecorded_functions: Vec::new(),
        blank: false,
        is_test: None,
        physical_lines: None,
        class_inventory_empty: None,
        class_inventory_site: None,
        evidence_id: EvidenceId::new(format!("EVD-{module}")),
    }
}

/// The modules `shop.a.x`, `shop.a.y` (package `shop.a`) and `shop.b.z` (package `shop.b`).
fn files() -> Vec<FileFact> {
    vec![
        file("shop.a.x", "shop.a"),
        file("shop.a.y", "shop.a"),
        file("shop.b.z", "shop.b"),
    ]
}

const X: (&str, &str) = ("shop.a.x", "shop.a");
const Y: (&str, &str) = ("shop.a.y", "shop.a");
const Z: (&str, &str) = ("shop.b.z", "shop.b");

fn pairs(edges: &[Edge]) -> Vec<(&str, &str)> {
    edges.iter().map(|e| (e.source(), e.target())).collect()
}

#[test]
fn a_self_import_gives_no_edge_at_either_level() {
    let (modules, packages) = both(&files(), &[import("I1", X, X, false)], &shop());
    assert!(modules.is_empty());
    assert!(packages.is_empty());
    // Two modules of one package give a module edge and no package edge.
    let (modules, packages) = both(&files(), &[import("I1", X, Y, false)], &shop());
    assert_eq!(pairs(&modules), vec![("shop.a.x", "shop.a.y")]);
    assert!(packages.is_empty());
}

#[test]
fn a_module_edge_needs_a_module_of_the_reply_and_a_package_edge_the_namespace() {
    let outside = ("shop.c.gone", "shop.c");
    let (modules, packages) = both(&files(), &[import("I1", X, outside, false)], &shop());
    assert!(modules.is_empty());
    assert_eq!(pairs(&packages), vec![("shop.a", "shop.c")]);
    // A package that only starts with the namespace text is outside it.
    let foreign = ("shopping.lib", "shopping");
    let (modules, packages) = both(&files(), &[import("I1", X, foreign, false)], &shop());
    assert!(modules.is_empty() && packages.is_empty());
}

#[test]
fn the_imports_of_one_pair_give_one_edge_with_both_counts() {
    let imports = [
        import("I2", X, Z, true),
        import("I1", X, Z, false),
        import("I3", Y, Z, true),
    ];
    let (modules, packages) = both(&files(), &imports, &shop());
    assert_eq!(
        pairs(&modules),
        vec![("shop.a.x", "shop.b.z"), ("shop.a.y", "shop.b.z")]
    );
    let first = &modules[0];
    assert_eq!(first.imports(), ["I1", "I2"]);
    assert_eq!((first.type_checking(), first.runtime()), (1, 1));
    assert_eq!((modules[1].type_checking(), modules[1].runtime()), (1, 0));
    assert_eq!(pairs(&packages), vec![("shop.a", "shop.b")]);
    assert_eq!(packages[0].imports(), ["I1", "I2", "I3"]);
    assert_eq!((packages[0].type_checking(), packages[0].runtime()), (2, 1));
}

#[test]
fn an_edge_is_bidirectional_only_when_its_reverse_exists() {
    let imports = [import("I1", X, Z, false), import("I2", Z, X, false)];
    let (modules, _) = both(&files(), &imports, &shop());
    assert!(modules.iter().all(Edge::bidirectional));
    let (modules, _) = both(&files(), &imports[..1], &shop());
    assert!(!modules[0].bidirectional());
}

#[test]
fn a_package_edge_uses_the_packages_of_the_import_record() {
    // A nested module: its package is not the parent of its module name in the record.
    let nested = ("shop.b.z", "shop.b.deep");
    let (_, packages) = both(&files(), &[import("I1", X, nested, false)], &shop());
    assert_eq!(pairs(&packages), vec![("shop.a", "shop.b.deep")]);
    assert_eq!(packages[0].level(), Level::Package);
}

#[test]
fn the_edge_id_is_the_stable_id_of_the_reference_engine() {
    let (from, to) = (("shop.a", "shop.a"), ("shop.b", "shop.b"));
    let files = [file("shop.a", "shop.a"), file("shop.b", "shop.b")];
    let (modules, packages) = both(&files, &[import("I1", from, to, false)], &shop());
    // `stable_id("EDGE", "module", "shop.a", "shop.b")` of `ir/facts.py`.
    assert_eq!(modules[0].id(), "EDGE-b046d2adb373145b");
    assert_eq!(packages[0].id(), "EDGE-43e62772497b6040");
}

/// The settings of the namespace `shop`.
fn shop() -> crate::settings::Settings {
    crate::settings::Settings::new("shop".to_owned(), None, Vec::new())
}

/// A joined system of two parts, `shop` and `lib`: the namespace SET, not an empty namespace.
fn joined() -> crate::settings::Settings {
    shop().with_namespaces(vec!["shop".to_owned(), "lib".to_owned()])
}

#[test]
fn an_import_into_another_part_is_an_edge_and_an_import_into_no_part_is_not() {
    let mut files = files();
    files.push(file("lib.m", "lib"));
    let into_lib = [import("I1", X, ("lib.m", "lib"), false)];
    // Alone, `shop` has no part `lib`: the target lies outside its namespace.
    let (_, packages) = both(&files, &into_lib, &shop());
    assert!(packages.is_empty());
    let (modules, packages) = both(&files, &into_lib, &joined());
    assert_eq!(pairs(&modules), vec![("shop.a.x", "lib.m")]);
    assert_eq!(pairs(&packages), vec![("shop.a", "lib")]);
    // A module that lies outside the namespaces of ALL parts stays foreign, exactly as in one part.
    let into_nowhere = [import("I1", X, ("zzz.q", "zzz"), false)];
    for settings in [shop(), joined()] {
        let (modules, packages) = both(&files, &into_nowhere, &settings);
        assert!(modules.is_empty() && packages.is_empty());
    }
}

#[test]
fn a_module_belongs_to_a_namespace_of_the_set_and_a_module_of_no_part_does_not() {
    let settings = joined();
    assert!(settings.in_namespace("shop.a.x") && settings.in_namespace("lib.m"));
    assert!(!settings.in_namespace("zzz.q") && !settings.in_namespace("shopping.lib"));
    assert!(!shop().in_namespace("lib.m"));
}

/// The rule: an empty namespace holds every module that no part with a longer namespace holds (a Python package that
/// the scan names without a prefix), in one part and in a joined system alike. A set without an empty namespace
/// holds nothing beyond its own namespaces.
#[test]
fn an_empty_namespace_holds_every_module_and_only_an_empty_one_does() {
    let single = shop().with_namespaces(vec![String::new()]);
    let joined_with_empty = shop().with_namespaces(vec![String::new(), "lib".to_owned()]);
    for settings in [&single, &joined_with_empty] {
        assert!(settings.in_namespace("zzz.q") && settings.namespace_is_open());
    }
    assert!(joined_with_empty.in_namespace("lib.m"));
    assert!(!joined().in_namespace("zzz.q") && !joined().namespace_is_open());
}
