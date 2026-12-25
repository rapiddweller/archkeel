// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: `archkeel-runner`, which will call `typed_reply` in the process of the core as it
// calls the TypeScript and Rust collectors (AD-406, AD-454).

use archkeel_facts::envelope::{Profile, Provenance, SectionName};
use archkeel_facts::protocol::reply_version;
use archkeel_source::test_tree::Tree;
use serde_json::json;

use super::{decode, typed_reply};

pub(crate) fn reply_of(files: &[(&str, &str)]) -> archkeel_facts::envelope::Reply {
    reply_with(files, true)
}

/// The reply of `files`, with or without the written call sites.
pub(crate) fn reply_with(
    files: &[(&str, &str)],
    call_sites: bool,
) -> archkeel_facts::envelope::Reply {
    let tree = Tree::new(files);
    let request = json!({
        "protocol_version": "17.0.0",
        "source": {"root": tree.path(), "git_head": "0".repeat(40), "dirty": false},
        "scope": {"roots": ["lib"], "namespace": "shop"},
        "resolver": {"language": "dart"},
    });
    let request = decode(request.to_string().as_bytes()).unwrap();
    let provenance = Provenance::native(Profile::Dart, ("0.0.0", "test"), ("rustc", "1.97"));
    typed_reply(
        &request,
        provenance,
        reply_version(request.protocol_version),
        call_sites,
        tree.scope(),
    )
    .unwrap()
}

#[test]
fn the_typed_reply_declares_symbols_imports_unknowns_and_calls() {
    let reply = reply_of(&[
        ("pubspec.yaml", "name: shop\nenvironment:\n  sdk: ^3.4.0\n"),
        ("lib/a.dart", "import 'b.dart';\nimport 'dart:io';\n"),
        ("lib/b.dart", ""),
    ]);
    let facts = &reply.facts;
    assert_eq!(facts.profile, Profile::Dart);
    assert_eq!(
        facts.capabilities.sections,
        [
            SectionName::Symbols,
            SectionName::Imports,
            SectionName::Unknowns,
            SectionName::Calls
        ]
    );
    assert!(facts.capabilities.resolution_features.is_empty());
    assert_eq!(facts.files.len(), 2);
    assert_eq!(facts.imports.len(), 2);
    assert!(facts.coverage.full_scope);
    assert_eq!(facts.coverage.files_parsed, 2);
    assert_eq!(facts.inputs.len(), 3, "two sources and pubspec.yaml");
}

#[test]
fn a_gap_of_the_survey_is_a_gap_of_the_reply() {
    let reply = reply_of(&[
        ("pubspec.yaml", "name: shop\n"),
        ("lib/a.dart", "import 'gone.dart';\n"),
    ]);
    assert!(!reply.facts.coverage.full_scope);
    assert!(reply
        .facts
        .coverage
        .gaps
        .iter()
        .any(|gap| gap.title.contains("DartTargetMissing")));
}

#[test]
fn written_classes_and_part_fields_keep_the_physical_evidence() {
    use archkeel_facts::{Section, SymbolFact};
    let reply = reply_of(&[
        ("pubspec.yaml", "name: shop\n"),
        (
            "lib/a.dart",
            "part 'piece.dart';\nclass Item { final int count; }\nenum Mode { first, second }\n",
        ),
        (
            "lib/piece.dart",
            "part of 'a.dart';\nclass PartItem { final String name; }\n",
        ),
    ]);
    let symbols = reply
        .facts
        .sections
        .iter()
        .find_map(|section| match section {
            Section::Symbols(rows) => Some(rows),
            _ => None,
        })
        .unwrap();
    assert_eq!(symbols.len(), 3);
    for (name, path, field) in [
        ("Item", "lib/a.dart", "count"),
        ("Mode", "lib/a.dart", "first"),
        ("PartItem", "lib/piece.dart", "name"),
    ] {
        let row = symbols
            .iter()
            .find(|r| matches!(r.payload(), SymbolFact::Class(data) if data.name == name))
            .unwrap();
        let data = match row.payload() {
            SymbolFact::Class(data) => Some(data),
            _ => None,
        }
        .expect("expected a Dart class fact");
        assert_eq!(data.source_file.as_deref(), Some(path));
        let class = reply
            .facts
            .evidence
            .iter()
            .find(|ev| ev.id == row.evidence_ids[0])
            .unwrap();
        assert_eq!(class.file, path);
        assert_eq!(class.line, if name == "Mode" { 3 } else { 2 });
        let attribute = data
            .attribute_declarations
            .iter()
            .find(|a| a.name == field)
            .unwrap();
        let evidence = reply
            .facts
            .evidence
            .iter()
            .find(|ev| ev.id == attribute.evidence_ids[0])
            .unwrap();
        assert_eq!((evidence.file.as_str(), evidence.line), (path, class.line));
        assert!(data
            .member_inventories
            .iter()
            .all(|i| i.status == archkeel_facts::vocab::InventoryStatus::Partial));
    }
}

#[test]
fn unowned_parts_and_syntax_errors_do_not_publish_symbols() {
    use archkeel_facts::Section;
    let reply = reply_of(&[
        ("pubspec.yaml", "name: shop\n"),
        ("lib/part.dart", "part of 'missing.dart';\nclass Wrong {}\n"),
        ("lib/bad.dart", "class Broken {\n"),
    ]);
    let symbols = reply
        .facts
        .sections
        .iter()
        .find_map(|section| match section {
            Section::Symbols(rows) => Some(rows),
            _ => None,
        })
        .unwrap();
    assert!(symbols.is_empty());
    assert!(!reply.facts.coverage.gaps.is_empty());
}

#[test]
fn duplicate_declarations_and_unsupported_types_stay_unknown() {
    use archkeel_facts::{Section, SymbolFact};
    let reply = reply_of(&[
        ("pubspec.yaml", "name: shop\n"),
        (
            "lib/a.dart",
            "part 'p.dart';\nclass Item {}\nextension E on int {}\n",
        ),
        ("lib/p.dart", "part of 'a.dart';\nclass Item {}\n"),
    ]);
    let rows = reply
        .facts
        .sections
        .iter()
        .find_map(|s| match s {
            Section::Symbols(rows) => Some(rows),
            _ => None,
        })
        .unwrap();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(
        |row| matches!(row.payload(), SymbolFact::Class(data) if !data.source_binding_unique)
    ));
    assert!(reply
        .facts
        .coverage
        .gaps
        .iter()
        .any(|g| g.title.contains("duplicate Dart declaration")));
    assert!(reply
        .facts
        .coverage
        .gaps
        .iter()
        .any(|g| g.title.contains("not represented")));
}

#[test]
fn real_dart_fixture_yields_explicit_class_fields() -> Result<(), String> {
    let source = include_bytes!("../../../../../../../fixtures/G-dart/lib/domain/entities.dart");
    let crate::parse::Parsed {
        syntax,
        declarations,
        ..
    } = crate::parse::DartParser::new().unwrap().directives(source);
    assert!(syntax.first_error.is_none());
    let order = declarations
        .iter()
        .find(|row| row.name == "OrderLine")
        .unwrap();
    assert_eq!(order.site.line, 5);
    let crate::syntax::DeclarationBody::Class { fields, .. } = &order.body else {
        return Err("OrderLine must be a class".into());
    };
    for (name, line) in [("description", 8), ("quantity", 9), ("unitCents", 10)] {
        assert!(fields
            .iter()
            .any(|(actual, site)| actual == name && site.line == line));
    }
    Ok(())
}

#[test]
fn duplicate_fields_remain_visible_as_unknown() {
    let reply = reply_of(&[
        ("pubspec.yaml", "name: shop\n"),
        ("lib/a.dart", "class Item { int x = 1; int x = 2; }\n"),
    ]);
    assert!(reply
        .facts
        .coverage
        .gaps
        .iter()
        .any(|g| g.title.contains("duplicate Dart field")));
}

#[test]
fn static_and_multiple_written_fields_have_distinct_evidence() {
    use archkeel_facts::{Section, SymbolFact};
    let reply = reply_of(&[
        ("pubspec.yaml", "name: shop\n"),
        (
            "lib/a.dart",
            "class Example { static const int first = 1, second = 2; int left = 0, right = 0; }\n",
        ),
    ]);
    let rows = reply
        .facts
        .sections
        .iter()
        .find_map(|s| match s {
            Section::Symbols(rows) => Some(rows),
            _ => None,
        })
        .unwrap();
    let data = match rows[0].payload() {
        SymbolFact::Class(data) => Some(data),
        _ => None,
    }
    .expect("expected a Dart class fact");
    for name in ["first", "second", "left", "right"] {
        assert!(
            data.attribute_declarations
                .iter()
                .any(|field| field.name == name),
            "missing {name}"
        );
    }
    let ids: std::collections::HashSet<_> = data
        .attribute_declarations
        .iter()
        .map(|f| f.definition_id.as_str())
        .collect();
    assert_eq!(ids.len(), 4);
    assert!(!data.source_member_binding_static);
}

#[test]
fn real_dart_source_is_published_with_its_real_line() {
    use archkeel_facts::{Section, SymbolFact};
    let source = include_str!("../../../../../../../fixtures/G-dart/lib/domain/entities.dart");
    let reply = reply_of(&[
        ("pubspec.yaml", "name: shop\n"),
        ("lib/entities.dart", source),
    ]);
    let rows = reply
        .facts
        .sections
        .iter()
        .find_map(|s| match s {
            Section::Symbols(rows) => Some(rows),
            _ => None,
        })
        .unwrap();
    let row = rows
        .iter()
        .find(|r| matches!(r.payload(), SymbolFact::Class(data) if data.name == "OrderLine"))
        .unwrap();
    let evidence = reply
        .facts
        .evidence
        .iter()
        .find(|ev| ev.id == row.evidence_ids[0])
        .unwrap();
    assert_eq!(
        (evidence.file.as_str(), evidence.line),
        ("lib/entities.dart", 5)
    );
    assert!(
        matches!(row.payload(), SymbolFact::Class(data) if data.attribute_declarations.iter().any(|field| field.name == "quantity"))
    );
}

#[test]
fn a_part_claimed_by_two_libraries_has_no_symbol_owner() {
    use archkeel_facts::Section;
    let reply = reply_of(&[
        ("pubspec.yaml", "name: shop\n"),
        ("lib/a.dart", "part 'p.dart';\n"),
        ("lib/b.dart", "part 'p.dart';\n"),
        ("lib/p.dart", "part of 'a.dart';\nclass Ambiguous {}\n"),
    ]);
    let symbols = reply
        .facts
        .sections
        .iter()
        .find_map(|s| match s {
            Section::Symbols(rows) => Some(rows),
            _ => None,
        })
        .unwrap();
    assert!(symbols.is_empty());
    assert!(reply
        .facts
        .coverage
        .gaps
        .iter()
        .any(|g| g.title.contains("more than one")));
}

#[test]
fn enum_fields_are_not_enum_values() {
    use archkeel_facts::{Section, SymbolFact};
    let reply = reply_of(&[
        ("pubspec.yaml", "name: shop\n"),
        (
            "lib/a.dart",
            "enum Mode { first, second; final int field = 1; }\n",
        ),
    ]);
    let symbols = reply
        .facts
        .sections
        .iter()
        .find_map(|s| match s {
            Section::Symbols(rows) => Some(rows),
            _ => None,
        })
        .unwrap();
    let data = match symbols[0].payload() {
        SymbolFact::Class(data) => Some(data),
        _ => None,
    }
    .expect("expected a Dart class fact");
    assert_eq!(data.enum_members.as_ref().unwrap(), &["first", "second"]);
    assert!(data
        .attribute_declarations
        .iter()
        .any(|f| f.name == "field"));
}

#[test]
fn mixin_and_function_alias_keep_part_evidence_without_proving_targets() -> Result<(), String> {
    use archkeel_facts::Section;
    let reply = reply_of(&[
        ("pubspec.yaml", "name: shop\n"),
        ("lib/a.dart", "part 'p.dart';\n"),
        (
            "lib/p.dart",
            "part of 'a.dart';\nmixin M<T> { T? value; }\ntypedef Callback<T> = T Function(T);\n",
        ),
    ]);
    assert!(reply.facts.coverage.gaps.is_empty());
    let rows = reply
        .facts
        .sections
        .iter()
        .find_map(|s| match s {
            Section::Symbols(rows) => Some(rows),
            _ => None,
        })
        .unwrap();
    assert_eq!(rows.len(), 2);
    for row in rows {
        let line = declaration_line(row.payload())?;
        let evidence = reply
            .facts
            .evidence
            .iter()
            .find(|e| e.id == row.evidence_ids[0])
            .unwrap();
        assert_eq!(
            (evidence.file.as_str(), evidence.line),
            ("lib/p.dart", line)
        );
    }
    Ok(())
}

fn declaration_line(symbol: &archkeel_facts::SymbolFact) -> Result<i64, String> {
    use archkeel_facts::vocab::{ClassKind, InventoryStatus, SymbolCategory};
    use archkeel_facts::SymbolFact;
    let line = match symbol {
        SymbolFact::Class(data) => {
            assert_eq!(data.name, "M");
            assert_eq!(data.class_kind, Some(ClassKind::Mixin));
            assert_eq!(data.attribute_declarations[0].name, "value");
            assert_eq!(data.member_inventories.len(), 2);
            assert!(data
                .member_inventories
                .iter()
                .all(|i| i.status == InventoryStatus::Partial));
            assert!(!data.source_member_binding_static);
            2
        }
        SymbolFact::TypeAlias(data) => {
            assert_eq!(data.name, "Callback");
            assert_eq!(data.module.as_str(), "shop.a");
            assert_eq!(data.source_file.as_deref(), Some("lib/p.dart"));
            assert_eq!(data.symbol_category, Some(SymbolCategory::TypeAlias));
            assert!(data.alias.is_none());
            assert!(!data.source_binding_unique);
            3
        }
        _ => return Err("unexpected Dart symbol".into()),
    };
    Ok(line)
}

#[test]
fn constrained_mixins_and_other_aliases_stay_open() {
    let crate::parse::Parsed {
        syntax,
        declarations,
        ..
    } = crate::parse::DartParser::new().unwrap().directives(
        b"mixin M on A {}\ntypedef Names = List<String>;\ntypedef int Function() Old(int x);\n",
    );
    assert!(declarations.is_empty());
    assert_eq!(
        syntax
            .concerns
            .iter()
            .map(|c| (c.kind.as_str(), c.span.line))
            .collect::<Vec<_>>(),
        [
            ("unsupported_declaration", 1),
            ("unsupported_declaration", 2),
            ("unsupported_declaration", 3)
        ]
    );
    assert!(syntax.concerns[0].message.contains("on-constraints"));
}
