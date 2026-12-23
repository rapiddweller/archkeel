// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: `scan` binds a Dart reply to the source tree, and admission accepts only a complete and
// consistent import survey (AD-468). Each planted claim refuses the reply.

use archkeel_source::ReadScope;
use std::fs;

use archkeel_facts::envelope::{OwnedFile, Profile, Reply, Target};
use archkeel_facts::ids::{ModuleName, PackageName};
use archkeel_facts::{ImportFact, Section};
use archkeel_source::test_tree::Tree;
use serde_json::json;

use super::*;

fn root(tree: &Tree) -> Root {
    let path = fs::canonicalize(&tree.root).unwrap();
    Root::of(path.to_str().unwrap()).unwrap()
}

fn project() -> Tree {
    Tree::new(&[
        ("pubspec.yaml", "name: shop\nenvironment:\n  sdk: ^3.4.0\n"),
        (
            "lib/a.dart",
            "import 'b.dart';\nimport 'dart:async';\nimport 'package:http/http.dart';\npart 'p.dart';\n",
        ),
        ("lib/b.dart", ""),
        ("lib/p.dart", "part of 'a.dart';\n"),
    ])
}

fn reply(tree: &Tree) -> Reply {
    let request = json!({
        "protocol_version": "17.0.0",
        "source": {"root": tree.path(), "git_head": "a".repeat(40), "dirty": false},
        "scope": {"roots": ["lib"], "namespace": "shop"},
        "resolver": {"language": "dart"},
    });
    crate::run::reply_of(Profile::Dart, request.to_string().as_bytes()).unwrap()
}

/// The refusal by admission or the check of the collector (AD-688).
fn refused(reply: Reply) -> String {
    archkeel_admission::ingest_typed(reply)
        .and_then(|ingested| crate::check(ingested.facts()))
        .expect_err("admission or the collector must refuse the claim")
}

fn imports(reply: &mut Reply) -> &mut Vec<archkeel_facts::Record<ImportFact>> {
    reply
        .facts
        .sections
        .iter_mut()
        .find_map(|section| match section {
            Section::Imports(records) => Some(records),
            _ => None,
        })
        .unwrap()
}

#[test]
fn admission_accepts_the_survey_with_its_part_owner() {
    let tree = project();
    let reply = reply(&tree);
    assert_eq!(reply.facts.files.len(), 2);
    assert_eq!(reply.facts.owned_files.len(), 1);
    assert_eq!(reply.facts.owned_files[0].owner.as_str(), "shop.a");
    assert_eq!(reply.facts.coverage.files_parsed, 3);
    assert!(reply.facts.coverage.full_scope);
    bound(&root(&tree), &ReadScope::Whole, &reply).unwrap();
    archkeel_admission::ingest_typed(reply).unwrap();
}

#[test]
fn a_part_alias_needs_the_library_that_owns_its_evidence() {
    let tree = Tree::new(&[
        ("pubspec.yaml", "name: shop\n"),
        ("lib/a.dart", "part 'p.dart';\n"),
        ("lib/b.dart", ""),
        (
            "lib/p.dart",
            "part of 'a.dart';\ntypedef Callback = void Function();\n",
        ),
    ]);
    let mut survey = reply(&tree);
    archkeel_admission::ingest_typed(survey.clone()).unwrap();

    survey.facts.owned_files[0].owner = ModuleName::new("shop.b");
    assert!(refused(survey).contains("source record evidence disagrees with its module"));
}

#[test]
fn a_part_does_not_hide_a_coverage_gap() {
    let tree = project();
    fs::write(
        tree.root.join("lib/a.dart"),
        "import 'missing.dart';\npart 'p.dart';\n",
    )
    .unwrap();
    let reply = reply(&tree);
    assert_eq!(reply.facts.coverage.files_parsed, 3);
    assert!(!reply.facts.coverage.full_scope);
    assert!(!reply.facts.coverage.gaps.is_empty());
    archkeel_admission::ingest_typed(reply).unwrap();
}

#[test]
fn a_changed_input_or_source_digest_is_refused() {
    let tree = project();
    let mut reply = reply(&tree);
    reply.facts.source.source_digest = "0".repeat(64);
    assert!(bound(&root(&tree), &ReadScope::Whole, &reply)
        .unwrap_err()
        .contains("source digest"));
    let reply = self::reply(&tree);
    fs::write(tree.root.join("lib/b.dart"), "// changed\n").unwrap();
    assert!(bound(&root(&tree), &ReadScope::Whole, &reply)
        .unwrap_err()
        .contains("differs from its digest"));
}

#[test]
fn a_part_without_an_owner_or_a_wrong_owner_is_refused() {
    let tree = project();
    let mut unowned = reply(&tree);
    unowned.facts.owned_files.clear();
    // AD-688: a parsed part without an owner is a parsed file without a module.
    assert!(refused(unowned).contains("each parsed source file needs an observed module"));
    let mut foreign = reply(&tree);
    foreign.facts.owned_files[0].owner = ModuleName::new("shop.nothing");
    assert!(refused(foreign).contains("no unique owner"));
    let mut module = reply(&tree);
    module.facts.owned_files.push(OwnedFile {
        rel_path: "lib/b.dart".to_owned(),
        module: ModuleName::new("shop.b"),
        owner: ModuleName::new("shop.a"),
    });
    assert!(refused(module).contains("no unique owner"));
}

#[test]
fn a_target_that_breaks_the_dart_uri_rules_is_refused() {
    let tree = project();
    // AD-688: admission refuses the planted target first (its record checks run before the
    // check of the collector); the check of the collector alone names the Dart rule.
    let edit = |change: &dyn Fn(&mut Target)| {
        let mut reply = reply(&tree);
        reply.facts.imports.iter_mut().for_each(change);
        let own = archkeel_dart_collector::check(&reply.facts)
            .err()
            .unwrap_or_default();
        assert!(!refused(reply).is_empty());
        own
    };
    let builtin = edit(&|target| {
        if let Target::Builtin { name, .. } = target {
            *name = "async".to_owned();
        }
    });
    assert!(builtin.contains("one dart: library"), "{builtin}");
    let external = edit(&|target| {
        if let Target::External { package, .. } = target {
            *package = PackageName::new("shop");
        }
    });
    assert!(external.contains("another package"), "{external}");
}

#[test]
fn an_import_with_known_symbols_or_a_specifier_is_refused() {
    let tree = project();
    let mut reply = reply(&tree);
    imports(&mut reply)[0].import_mut().symbols_known = true;
    // AD-749: a named record has a known binding; a namespace import with known symbols is not
    // a named record, so the claim is inconsistent.
    assert!(refused(reply).contains("a named Dart import has a known binding"));
}

#[test]
fn a_dart_test_exclusion_is_accepted_by_the_configuration() {
    let config = "[scan]\nlanguage = \"dart\"\nroots = [\"lib\"]\nnamespace = \"shop\"\n\
                  exclude_test_sources = true\n";
    let parsed =
        crate::producers::settings::parse(config.as_bytes(), "archkeel.toml", true).unwrap();
    assert!(parsed.exclude_test_sources);
}

#[test]
fn coverage_gaps_that_are_not_the_unknowns_are_refused() {
    let tree = Tree::new(&[
        ("pubspec.yaml", "name: shop\nenvironment:\n  sdk: ^3.4.0\n"),
        ("lib/a.dart", "import 'gone.dart';\n"),
    ]);
    let mut reply = reply(&tree);
    assert!(!reply.facts.coverage.gaps.is_empty());
    for section in &mut reply.facts.sections {
        if let Section::Unknowns(records) = section {
            records.clear();
        }
    }
    let own = archkeel_dart_collector::check(&reply.facts)
        .err()
        .unwrap_or_default();
    assert_eq!(own, "the coverage gaps must be the unknowns of the survey");
    assert!(!refused(reply).is_empty());
}

#[test]
fn a_part_with_two_owners_is_refused() {
    let tree = project();
    let mut reply = reply(&tree);
    let mut second = reply.facts.owned_files[0].clone();
    second.owner = ModuleName::new("shop.b");
    reply.facts.owned_files.push(second);
    assert!(refused(reply).contains("no unique owner"));
}

/// The section does not claim that dependency symbols are resolved.
#[test]
fn the_survey_registers_its_sections_and_the_interface_needs_no_feature() {
    use archkeel_facts::envelope::{LimitSupport, SectionName};
    let tree = project();
    let symbols = reply(&tree);
    assert_eq!(
        symbols
            .facts
            .capabilities
            .sections
            .iter()
            .filter(|section| **section == SectionName::Symbols)
            .count(),
        1
    );
    assert_eq!(
        symbols
            .facts
            .sections
            .iter()
            .filter(|section| matches!(section, archkeel_facts::Section::Symbols(_)))
            .count(),
        1
    );
    assert_eq!(
        symbols.facts.profile_limits.unwrap().dependency_symbols,
        LimitSupport::Unsupported
    );
    archkeel_admission::ingest_typed(symbols).expect("the published sections are registered");
    let mut interface = reply(&tree);
    if let Some(limits) = interface.facts.profile_limits.as_mut() {
        limits.interface_boundary = LimitSupport::Supported;
    }
    archkeel_admission::ingest_typed(interface).expect("the interface statement needs no feature");
}

#[test]
fn admission_accepts_physical_part_symbol_evidence_and_rejects_foreign_sites() {
    let tree = project();
    fs::write(
        tree.root.join("lib/p.dart"),
        "part of 'a.dart';\nclass PartItem { final String name; }\n",
    )
    .unwrap();
    let reply = reply(&tree);
    bound(&root(&tree), &ReadScope::Whole, &reply).unwrap();
    archkeel_admission::ingest_typed(reply.clone()).unwrap();
    let mut invalid = reply;
    let other = invalid
        .facts
        .evidence
        .iter()
        .find(|ev| ev.file == "lib/b.dart")
        .unwrap()
        .id
        .clone();
    let rows = invalid
        .facts
        .sections
        .iter_mut()
        .find_map(|section| match section {
            Section::Symbols(rows) => Some(rows),
            _ => None,
        })
        .unwrap();
    rows[0].evidence_ids = vec![other];
    assert!(refused(invalid).contains("evidence disagrees"));
}
