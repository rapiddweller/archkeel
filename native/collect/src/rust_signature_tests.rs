// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use std::fs;

use archkeel_facts::data::CallableData;
use archkeel_facts::envelope::{Evidence, Facts, ProtocolVersion, Reply};
use archkeel_facts::ids::EvidenceId;
use archkeel_facts::nested::Parameter;
use archkeel_facts::type_shape::{Binding, TypeShape};
use archkeel_facts::{Section, SymbolFact};

use super::repository;
use crate::tests::{identity, scan};

fn collect(source: &str) -> Reply {
    let root = repository();
    fs::write(root.join("src/lib.rs"), source).unwrap();
    scan(&identity(root.to_str().unwrap()), 1 << 26)
        .unwrap()
        .reply
        .reply()
        .clone()
}

fn callables(facts: &mut Facts) -> impl Iterator<Item = &mut CallableData> {
    facts
        .sections
        .iter_mut()
        .filter_map(|section| match section {
            Section::Symbols(rows) => Some(rows),
            _ => None,
        })
        .flatten()
        .filter_map(|row| match &mut row.data {
            SymbolFact::Function(call) | SymbolFact::Method(call) => Some(call),
            _ => None,
        })
}

#[test]
fn admits_and_saves_signature_type_links_under_the_new_versions() {
    let mut reply = collect("pub struct Model;\npub fn measured(model: &Model) {}\n");
    let id = reply
        .facts
        .sections
        .iter()
        .find_map(|section| {
            let Section::Symbols(rows) = section else {
                return None;
            };
            rows.iter().find_map(|row| match &row.data {
                SymbolFact::Class(class) if class.name == "Model" => {
                    Some((row.id.clone(), class.qualified_name.clone()))
                }
                _ => None,
            })
        })
        .unwrap();
    let shape = TypeShape::Named {
        text: "&Model".to_owned(),
        binding: Binding::Defined {
            definition_id: Some(id.0),
            target: id.1,
        },
    };
    let call = callables(&mut reply.facts).next().unwrap();
    call.parameters[0].shape = Some(shape.clone());

    crate::run::check(&reply.facts).unwrap();
    assert!(archkeel_store::ingest_typed(reply.clone()).is_err());
    reply.protocol_version = ProtocolVersion::V15;
    let linked = archkeel_store::ingest_typed(reply).unwrap();
    let bytes = archkeel_store::save_reply(&linked).unwrap();
    let saved = archkeel_store::ingest_reply(&bytes, 1 << 26).unwrap();
    assert!(!saved.linked());
    let mut reply = saved.reply().clone();
    assert_eq!(reply.protocol_version, ProtocolVersion::V16);
    assert_eq!(
        callables(&mut reply.facts).next().unwrap().parameters[0].shape,
        Some(shape)
    );
}

#[test]
fn rejects_forged_signature_fields_in_the_producer_hook() {
    let reply = collect("pub fn measured(a: i32, b: bool) -> u8 { 0 }\n");
    type Change = fn(&mut CallableData);
    let cases: [(&str, Change); 7] = [
        ("swapped parameter types", |call| {
            call.parameters[0].annotation = Some("bool".to_owned());
            call.parameters[1].annotation = Some("i32".to_owned());
            let first = call.parameters[0].annotation_evidence_id.clone();
            call.parameters[0].annotation_evidence_id =
                call.parameters[1].annotation_evidence_id.clone();
            call.parameters[1].annotation_evidence_id = first;
        }),
        ("swapped parameter and return", |call| {
            std::mem::swap(&mut call.returns, &mut call.parameters[0].annotation);
            std::mem::swap(
                &mut call.returns_evidence_id,
                &mut call.parameters[0].annotation_evidence_id,
            );
        }),
        ("wrong position", |call| call.parameters.swap(0, 1)),
        ("duplicate name", |call| {
            call.parameters[1].name = "a".to_owned()
        }),
        ("dropped parameter", |call| {
            call.parameters.pop();
        }),
        ("added parameter", |call| {
            call.parameters.push(call.parameters[0].clone())
        }),
        ("forged return", |call| {
            call.returns = Some("ForgedType".to_owned())
        }),
    ];
    for (name, change) in cases {
        let mut forged = reply.clone();
        let method = callables(&mut forged.facts)
            .find(|call| call.name == "measured")
            .unwrap();
        assert_eq!(method.signature_complete, Some(true));
        change(method);
        assert!(crate::run::check(&forged.facts).is_err(), "{name}");
    }
}

#[test]
fn keeps_unsafe_or_oversize_signatures_incomplete() {
    let mut reply = collect(&format!(
        r#"
        pub fn comment(value: /* i32 */ bool) {{}}
        pub fn string(value: T<{{"i32"}}>) {{}}
        pub fn character() -> T<{{'x'}}> {{ loop {{}} }}
        pub fn long(value: {}i32) {{}}
        "#,
        " ".repeat(4096)
    ));
    for name in ["comment", "string", "character", "long"] {
        let mut forged = reply.clone();
        let callable = callables(&mut forged.facts)
            .find(|call| call.name == name)
            .unwrap();
        assert_eq!(callable.signature_complete, Some(false), "{name}");
        assert!(callable.parameters.is_empty());
        assert!(callable.parameter_list_evidence_id.is_none());
        callable.signature_complete = Some(true);
        assert!(crate::run::check(&forged.facts).is_err(), "{name}");
    }
    let call = callables(&mut reply.facts)
        .find(|call| call.name == "comment")
        .unwrap();
    call.returns = Some("i32".to_owned());
    assert!(crate::run::check(&reply.facts).is_err());
}

#[test]
fn rejects_position_claims_for_comments_and_literals_in_real_source() {
    for annotation in ["/* Hidden */ bool", "T<{ \"Hidden\" }>", "T<{ '\\u{78}' }>"] {
        let position = format!("value: {annotation}");
        let signature = format!("fn measured({position})");
        let mut reply = collect(&format!("{signature} {{}}\n"));
        let start = i64::try_from("fn measured(".len()).unwrap();
        let signature_id = add_span(&mut reply.facts, 0, &signature);
        let list_id = add_span(&mut reply.facts, start, &position);
        let type_id = add_span(&mut reply.facts, start + 7, annotation);
        let call = callables(&mut reply.facts)
            .find(|call| call.name == "measured")
            .unwrap();
        call.signature_complete = Some(true);
        call.signature_evidence_id = Some(signature_id);
        call.parameter_list_evidence_id = Some(list_id.clone());
        call.parameters.push(Parameter {
            name: "value".to_owned(),
            kind: "positional".to_owned(),
            annotation: Some(annotation.to_owned()),
            annotation_evidence_id: Some(type_id),
            position_evidence_id: Some(list_id),
            default: None,
            default_known: true,
            shape: None,
        });
        assert!(archkeel_store::ingest_typed(reply.clone()).is_ok());
        assert!(crate::run::check(&reply.facts).is_err(), "{annotation}");
    }
}

fn add_span(facts: &mut Facts, column: i64, text: &str) -> EvidenceId {
    let mut span = Evidence::at("src/lib.rs", 1, 1, column, text);
    span.id = EvidenceId::new(format!("TEST-RUST-SPAN-{column}"));
    let id = span.id.clone();
    facts.evidence.push(span);
    id
}

#[test]
fn rejects_using_the_where_clause_as_an_empty_parameter_list() {
    let source = "fn measured<T>(value: T) where T: Fn() {}\n";
    let mut reply = collect(source);
    let position = i64::try_from(source.find("()").unwrap() + 1).unwrap();
    let empty = add_span(&mut reply.facts, position, "");
    let call = callables(&mut reply.facts)
        .find(|call| call.name == "measured")
        .unwrap();
    assert_eq!(call.signature_complete, Some(true));
    call.parameter_list_evidence_id = Some(empty);
    call.parameters.clear();
    assert!(crate::run::check(&reply.facts).is_err());
}

#[test]
fn binds_generics_lifetimes_receivers_and_empty_lists() {
    let mut reply = collect(
        r#"
        pub fn empty() {}
        pub fn generic<'a, T>(
            café: &'a str,
            b: &'static str,
            c: Vec<&'a T>,
            d: impl Fn(&str) -> bool,
        ) -> &'a str { café }
        pub struct Thing;
        impl Thing {
            pub fn owned(self) {}
            pub fn method(&self, x: i32) -> bool { true }
            pub fn mutable(&mut self) {}
        }
        "#,
    );
    crate::run::check(&reply.facts).unwrap();
    for callable in callables(&mut reply.facts) {
        assert_eq!(callable.signature_complete, Some(true), "{}", callable.name);
        assert!(callable.parameter_list_evidence_id.is_some());
        assert!(callable
            .parameters
            .iter()
            .all(|p| p.position_evidence_id.is_some()));
        match callable.name.as_str() {
            "generic" => {
                let types: Vec<_> = callable
                    .parameters
                    .iter()
                    .filter_map(|p| p.annotation.as_deref())
                    .collect();
                assert_eq!(
                    types,
                    [
                        "&'a str",
                        "&'static str",
                        "Vec<&'a T>",
                        "impl Fn(&str) -> bool"
                    ]
                );
                assert_eq!(callable.returns.as_deref(), Some("&'a str"));
            }
            "empty" => assert!(callable.parameters.is_empty()),
            _ => assert_eq!(callable.parameters[0].name, "self"),
        }
    }
}
