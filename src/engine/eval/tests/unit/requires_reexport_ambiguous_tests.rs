// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Negative controls for ambiguous alias handling in `member_use_matches`, `is_opaque_target`,
//! and `in_through` (`requires_uses.rs`).

use archkeel_facts::data::ReferenceData;
use archkeel_facts::envelope::Profile;
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName};
use archkeel_facts::nested::AttributeDeclaration;
use archkeel_facts::nullable::Nullable;
use archkeel_facts::sections::Section;
use archkeel_facts::vocab::{Area, EvidenceClass, Status, Use as VocabUse};
use archkeel_facts::{Record, ReferenceFact, SymbolFact};
use serde_json::json;

use super::reexport_tests::{add_local_import, add_ref_edge, eval_reexport_scenario, lang_vis};
use crate::tree_tests::verdict;

fn add_export_session_id_attr_and_ref(reply: &mut archkeel_facts::envelope::Reply) {
    if let Some(Section::Symbols(syms)) = reply
        .facts
        .sections
        .iter_mut()
        .find(|s| matches!(s, Section::Symbols(_)))
    {
        for rec in syms.iter_mut() {
            if rec.title != "app.io.exporters.session.ExportSession" {
                continue;
            }
            let SymbolFact::Class(cls) = &mut rec.data else {
                continue;
            };
            let attr_id = FactId::new("ATTR-ExportSession-id");
            cls.attribute_declarations.push(AttributeDeclaration {
                annotation: Some("str".to_owned()),
                shape: None,
                constant: Nullable::Absent,
                decorator_evidence_ids: None,
                decorators: None,
                definition_id: attr_id.clone(),
                evidence_ids: vec![EvidenceId::new("EVD-sess")],
                inferred_builtin_type: None,
                literal_value: None,
                name: "id".to_owned(),
                is_static: None,
                visibility: archkeel_facts::nested::VisibilityDetail {
                    kind: "public".into(),
                    ..lang_vis("id")
                },
            });
            if let Some(inv) = cls.member_inventories.first_mut() {
                inv.definition_ids.push(attr_id);
            }
        }
    }
    if let Some(Section::References(refs)) = reply
        .facts
        .sections
        .iter_mut()
        .find(|s| matches!(s, Section::References(_)))
    {
        refs.push(Record {
            id: FactId::new("REF-opaque-attr"),
            evidence_class: EvidenceClass::Fact,
            area: Area::CallHierarchy,
            title: "ref opaque attr".to_owned(),
            subjects: vec!["app.runtime.runner.run".to_owned()],
            evidence_ids: vec![EvidenceId::new("EVD-run")],
            fact_ids: Vec::new(),
            data: ReferenceFact::Reference(ReferenceData::new(
                "session.id".to_owned(),
                (
                    ModuleName::new("app.runtime.runner"),
                    "app.runtime.runner.run".to_owned(),
                ),
                (Status::Resolved, VocabUse::Attribute),
                vec!["app.io.exporters.session.ExportSession.id".to_owned()],
            )),
        });
    }
}

#[test]
fn a_written_alias_without_a_declaration_needs_visibility_even_with_an_exact_grant() {
    use archkeel_facts::vocab::Visibility;

    for (visibility, expected) in [
        (Nullable::Value(Visibility::PublicName), "PASS"),
        (Nullable::Value(Visibility::Private), "FAIL"),
        (Nullable::Absent, "UNKNOWN"),
    ] {
        let outcomes = eval_reexport_scenario(
            Profile::Python,
            "app",
            None,
            json!(["api.buffered_exporter_names"]),
            json!([]),
            |reply| {
                add_local_import(
                    reply,
                    "IMP-alias",
                    ("app/runtime/runner.py", "app.runtime.runner"),
                    ("app/io/api.py", "app.io.api"),
                    "buffered_exporter_names",
                    vec!["app.io.api.buffered_exporter_names"],
                    (false, true),
                );
                let entry = reply
                    .facts
                    .sections
                    .iter_mut()
                    .find_map(|section| match section {
                        Section::Imports(records) => records.last_mut(),
                        _ => None,
                    })
                    .unwrap()
                    .import_mut();
                entry.written_binding = Some(true);
                entry.symbol_visibility = visibility;
            },
        );
        for rule in ["INTERFACE", "REQUIRES"] {
            let (actual, reason) = verdict(&outcomes, rule);
            assert_eq!(actual, expected, "{rule}: {reason:?}");
        }
    }
}

#[test]
fn ambiguous_defining_entity_holds_member_use_match_unknown() {
    // Only the defining entity (`app.io.exporters.session.ExportSession`) has an incomplete import,
    // while `Grant.uses` has `binding: "app.io.api:ExportSession"` (not itself marked ambiguous).
    // Must stay UNKNOWN, never false FAIL (`UseMatch::Mismatch`).
    let outcome = eval_reexport_scenario(
        Profile::Python,
        "app",
        None,
        json!([]),
        json!([{
            "type": "ExportSession",
            "members": ["create_tables"]
        }]),
        |reply| {
            add_local_import(
                reply,
                "IMP-ambig-definer",
                ("app/io/exporters/memstore.py", "app.io.exporters.memstore"),
                ("app/io/exporters/session.py", "app.io.exporters.session"),
                "ExportSession",
                vec![],
                (false, false),
            );
            add_ref_edge(
                reply,
                "REF-definer",
                "app.io.exporters.session.ExportSession.create_tables",
            );
        },
    );
    assert_eq!(verdict(&outcome, "REQUIRES").0, "UNKNOWN");
}

#[test]
fn projection_requires_a_proven_reexport_and_never_grants_a_method() {
    for (complete, call, expected) in [
        (true, false, "PASS"),
        (false, false, "UNKNOWN"),
        (true, true, "FAIL"),
    ] {
        let out = eval_reexport_scenario(
            Profile::Python,
            "app",
            Some(json!([{"kind":"record","name":"ExportSession",
                "binding":"app.io.api:ExportSession","projection":[],
                "methods":[{"name":"create_tables"}]}])),
            json!([]),
            json!([{"type":"ExportSession","projection":true}]),
            |reply| {
                add_local_import(
                    reply,
                    "IMP-session",
                    ("app/io/api.py", "app.io.api"),
                    ("app/io/exporters/session.py", "app.io.exporters.session"),
                    "ExportSession",
                    vec![],
                    (true, complete),
                );
                add_export_session_id_attr_and_ref(reply);
                if call {
                    add_ref_edge(
                        reply,
                        "REF-method",
                        "app.io.exporters.session.ExportSession.create_tables",
                    );
                }
            },
        );
        let (actual, reason) = verdict(&out, "REQUIRES");
        assert_eq!(actual, expected, "{complete} {call}: {reason:?}");
    }
}

#[test]
fn ambiguous_opaque_reexport_facade_holds_opaque_field_access_unknown() {
    // `ExportSession` is opaque on the re-export facade `app.io.api:ExportSession` with empty `uses`,
    // `io.api` has an incomplete re-export to `app.io.exporters.session.ExportSession`, and consumer
    // reads `ExportSession.id`. Must stay UNKNOWN, never false PASS (`Permission::Allowed`).
    let outcome = eval_reexport_scenario(
        Profile::Python,
        "app",
        Some(json!([{
            "kind": "opaque",
            "name": "ExportSession",
            "binding": "app.io.api:ExportSession"
        }])),
        json!(["api.buffered_exporter_names"]),
        json!([]),
        |reply| {
            add_local_import(
                reply,
                "IMP-ambig-opaque",
                ("app/io/api.py", "app.io.api"),
                ("app/io/exporters/session.py", "app.io.exporters.session"),
                "ExportSession",
                vec![],
                (true, false),
            );
            add_export_session_id_attr_and_ref(reply);
        },
    );
    assert_eq!(verdict(&outcome, "REQUIRES").0, "UNKNOWN");
}

#[test]
fn ambiguous_through_port_holds_method_access_unknown() {
    // Non-empty `uses` does not cover `create_tables`, while `through` names the ambiguous
    // re-export facade method `app.io.api:ExportSession.create_tables`. Must stay UNKNOWN, never
    // false FAIL (`Permission::Denied`).
    let outcome = eval_reexport_scenario(
        Profile::Python,
        "app",
        Some(json!([
            {
                "kind": "record",
                "name": "ExportSession",
                "binding": "app.io.api:ExportSession",
                "fields": [{"name": "id", "type": "text"}],
                "methods": [{"name": "create_tables", "binding": "app.io.api.ExportSession:create_tables"}]
            },
            {
                "kind": "record",
                "name": "Other",
                "binding": "app.io.other:Other",
                "fields": [{"name": "ping", "type": "text"}]
            }
        ])),
        json!(["api.create_tables"]),
        json!([{
            "type": "Other",
            "members": ["ping"]
        }]),
        |reply| {
            add_local_import(
                reply,
                "IMP-ambig-through",
                ("app/io/api.py", "app.io.api"),
                ("app/io/exporters/session.py", "app.io.exporters.session"),
                "ExportSession",
                vec![],
                (true, false),
            );
            add_ref_edge(
                reply,
                "REF-through",
                "app.io.exporters.session.ExportSession.create_tables",
            );
        },
    );
    assert_eq!(verdict(&outcome, "REQUIRES").0, "UNKNOWN");
}
