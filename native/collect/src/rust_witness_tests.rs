// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use std::fs;
use std::path::Path;

use archkeel_facts::data::{CallData, CallableData};
use archkeel_facts::envelope::{Evidence, Facts, ProtocolVersion, Reply};
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId};
use archkeel_facts::nested::{CallOperation, WrittenCallTarget};
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::Status;
use archkeel_facts::{CallFact, CommonData, Record, Section, SymbolFact};

use super::repository;
use crate::tests::{identity, scan};

fn fixture() -> Reply {
    observe(
        r#"
        fn first() {}
        fn second() {}
        fn run(f: fn()) { first(); f(); }
        struct A;
        struct B;
        impl A {
            fn start(&self) { self.finish(); }
            fn finish(&self) {}
            fn open(&self, other: &A) { other.finish(); }
        }
        impl B { fn finish(&self) {} }
    "#,
    )
}

fn observe(source: &str) -> Reply {
    let root = repository();
    fs::write(root.join("src/lib.rs"), source).unwrap();
    collected(&root)
}

fn collected(root: &Path) -> Reply {
    let reply = scan(&identity(root.to_str().unwrap()), 1 << 26)
        .unwrap()
        .reply
        .reply()
        .clone();
    crate::run::check(&reply.facts).unwrap();
    reply
}

#[test]
fn a_crate_path_keeps_the_root_of_a_secondary_cargo_target() {
    let root = repository();
    fs::create_dir_all(root.join("src/bin")).unwrap();
    fs::write(
        root.join("src/bin/tool.rs"),
        "fn target() {}\nfn main() { crate::target(); }\n",
    )
    .unwrap();
    let mut reply = collected(&root);
    let call = call_at(&mut reply.facts, "crate::target", ".bin_tool.main");
    let proof = call.data.data().written_target.as_ref().unwrap();
    assert!(proof.source_root.as_str().ends_with(".bin_tool"));
}

fn symbol<'a>(facts: &'a Facts, suffix: &str) -> (&'a Record<SymbolFact>, &'a CallableData) {
    facts
        .sections
        .iter()
        .filter_map(|section| match section {
            Section::Symbols(rows) => Some(rows),
            _ => None,
        })
        .flatten()
        .find_map(|row| match &row.data {
            SymbolFact::Function(callable) | SymbolFact::Method(callable)
                if callable.qualified_name.ends_with(suffix) =>
            {
                Some((row, callable))
            }
            _ => None,
        })
        .unwrap()
}

fn call_at<'a>(facts: &'a mut Facts, expression: &str, scope: &str) -> &'a mut Record<CallFact> {
    facts
        .sections
        .iter_mut()
        .filter_map(|section| match section {
            Section::Calls(rows) => Some(rows),
            _ => None,
        })
        .flatten()
        .find(|row| {
            let call = row.data.data();
            call.expression == expression && call.source_scope.ends_with(scope)
        })
        .unwrap()
}

fn call_data(row: &mut Record<CallFact>) -> &mut CallData {
    match &mut row.data {
        CallFact::Calls(call) => Some(call),
        _ => None,
    }
    .expect("expected a Rust call")
}

fn retarget(
    row: &mut Record<CallFact>,
    (target, declaration): (&Record<SymbolFact>, &CallableData),
    operation: CallOperation,
) {
    let expression_evidence_id = row.evidence_ids[1].clone();
    let call = call_data(row);
    call.status = Status::Resolved;
    call.targets = vec![declaration.qualified_name.clone()];
    call.target_evidence_ids = Some(target.evidence_ids.clone());
    call.candidate_count = 1;
    call.reason = None;
    call.written_target = Some(WrittenCallTarget {
        definition_id: target.id.clone(),
        expression_evidence_id,
        source_root: call.source_module.clone(),
        operation,
    });
}

fn refused(reply: Reply) {
    let stored = archkeel_store::ingest_reply(&compress(&reply), 1 << 26).unwrap();
    assert!(crate::run::check(&stored.reply().facts).is_err());
}

fn forge_operation(facts: &mut Facts, call_id: &FactId, text: &str, column: i64) {
    let mut rows = facts
        .sections
        .iter_mut()
        .filter_map(|section| match section {
            Section::Calls(rows) => Some(rows),
            _ => None,
        })
        .flatten();
    let row = rows.find(|row| row.id == *call_id).unwrap();
    let old = row.evidence_ids[1].clone();
    let mut operation = facts
        .evidence
        .iter()
        .find(|site| site.id == old)
        .unwrap()
        .clone();
    operation.column = column;
    operation.excerpt = text.to_owned();
    let target = call_data(row).written_target.as_mut().unwrap();
    operation.id = forged_operation_id(&operation, call_id, target);
    target.expression_evidence_id = operation.id.clone();
    row.evidence_ids[1] = operation.id.clone();
    facts.evidence.push(operation);
}

fn forged_operation_id(
    operation: &Evidence,
    call: &FactId,
    target: &WrittenCallTarget,
) -> EvidenceId {
    let span = stable_id(
        "RSSPAN",
        &[
            Part::Text(&operation.file),
            Part::Number(operation.line),
            Part::Number(operation.end_line),
            Part::Number(operation.column),
            Part::Text(&operation.excerpt),
        ],
    );
    EvidenceId::new(stable_id(
        "RSCALLPROOF",
        &[
            Part::Text(&span),
            Part::Text(call.as_str()),
            Part::Text(target.definition_id.as_str()),
            Part::Text(target.source_root.as_str()),
            Part::Text(target.operation.as_str()),
        ],
    ))
}

#[test]
fn rejects_a_rehashed_callee_that_disagrees_with_the_source_line() {
    let reply = fixture();
    let target = symbol(&reply.facts, ".second");
    let mut forged = reply.clone();
    let row = call_at(&mut forged.facts, "first", ".run");
    retarget(row, target, CallOperation::FunctionPath);
    call_data(row).expression = "second".to_owned();
    let (id, anchor) = (row.id.clone(), row.evidence_ids[0].clone());
    let anchor = forged
        .facts
        .evidence
        .iter()
        .find(|site| site.id == anchor)
        .unwrap();
    assert!(anchor.excerpt.contains("first(); f();"));
    let column = anchor.column - 6;
    forge_operation(&mut forged.facts, &id, "second(", column);
    refused(forged);
}

#[test]
fn rejects_coherent_call_evidence_from_different_file_bytes() {
    let root = repository();
    let path = root.join("src/lib.rs");
    let actual = "fn first() {}\nfn second() {}\nfn run(f: fn()) { first(); f(); }\n";
    let forged = "fn first() {}\nfn second() {}\nfn run(f: fn()) {second(); f(); }\n";
    fs::write(&path, actual).unwrap();
    let observed = collected(&root);
    let root_path = root.to_str().unwrap();
    let check = |facts: &Facts| crate::producer::check_at(facts, Some((root_path, false)));
    check(&observed.facts).unwrap();

    // Generate every position, digest and ID from the alternate text.
    fs::write(&path, forged).unwrap();
    let mut alternate = collected(&root);
    check(&alternate.facts).unwrap();
    assert!(call_at(&mut alternate.facts, "second", ".run")
        .data
        .data()
        .written_target
        .is_some());
    fs::write(&path, actual).unwrap();

    let stored = archkeel_store::ingest_reply(&compress(&alternate), 1 << 26).unwrap();
    assert_eq!(
        check(&stored.reply().facts).unwrap_err(),
        "Rust call source digest changed: src/lib.rs"
    );
    alternate.facts.inputs = observed.facts.inputs.clone();
    alternate.facts.source.source_digest = observed.facts.source.source_digest.clone();
    let stored = archkeel_store::ingest_reply(&compress(&alternate), 1 << 26).unwrap();
    assert_eq!(
        check(&stored.reply().facts).unwrap_err(),
        "Rust call source differs at src/lib.rs:3"
    );
}

#[test]
fn rejects_a_rehashed_excerpt_with_the_same_normalized_name_and_position() {
    let mut forged = observe("fn first() {}\nfn run() { first (); }\n");
    let row = call_at(&mut forged.facts, "first", ".run");
    assert!(row.data.data().written_target.is_some());
    let (id, anchor) = (row.id.clone(), row.evidence_ids[0].clone());
    let anchor = forged
        .facts
        .evidence
        .iter()
        .find(|site| site.id == anchor)
        .unwrap();
    let column = anchor.column - 6;
    forge_operation(&mut forged.facts, &id, "first\t(", column);
    refused(forged);
}

#[test]
fn rejects_a_rehashed_callee_at_text_inside_a_comment_or_string() {
    for source in [
        "fn first() {}\nfn run() { first(); /* first( */ }\n",
        "fn first() {}\nfn run() { first(); let _ = \"first(\"; }\n",
    ] {
        let root = repository();
        fs::write(root.join("src/lib.rs"), source).unwrap();
        let mut forged = collected(&root);
        let row = call_at(&mut forged.facts, "first", ".run");
        assert!(row.data.data().written_target.is_some());
        let (id, anchor) = (row.id.clone(), row.evidence_ids[0].clone());
        let anchor = forged
            .facts
            .evidence
            .iter_mut()
            .find(|site| site.id == anchor)
            .unwrap();
        let column = i64::try_from(anchor.excerpt.rfind("first(").unwrap()).unwrap();
        anchor.column = column + 5;
        forge_operation(&mut forged.facts, &id, "first(", column);
        let stored = archkeel_store::ingest_reply(&compress(&forged), 1 << 26).unwrap();
        let facts = &stored.reply().facts;
        crate::run::check(facts).unwrap();
        assert_eq!(
            crate::producer::check_at(facts, Some((root.to_str().unwrap(), false))).unwrap_err(),
            "Rust call has no matching syntax at src/lib.rs:2"
        );
    }
}

#[test]
fn links_a_call_with_string_and_char_arguments_on_the_same_line() {
    let mut reply = observe(
        "fn each(_: &str, _: char) {}\nfn run() { /* before */ each(\"measurement_budgets\", 'x'); }\n",
    );
    assert!(call_at(&mut reply.facts, "each", ".run")
        .data
        .data()
        .written_target
        .is_some());
}

#[test]
fn current_callable_evidence_round_trips_without_granting_archive_authority() {
    let reply = fixture();
    assert_eq!(reply.protocol_version, ProtocolVersion::V13);
    let stored = archkeel_store::ingest_typed(reply.clone()).unwrap();
    let bytes = archkeel_store::save_reply(&stored).unwrap();
    let archive = archkeel_store::ingest_reply(&bytes, 1 << 26).unwrap();
    assert_eq!(archive.reply().protocol_version, ProtocolVersion::V14);
    assert_eq!(archive.reply().facts.sections, reply.facts.sections);
    assert!(!archive.linked());
    assert!(archkeel_store::ingest_typed(archive.reply().clone()).is_err());
    for version in [ProtocolVersion::V11, ProtocolVersion::V12] {
        let mut mistagged = reply.clone();
        mistagged.protocol_version = version;
        assert!(archkeel_store::ingest_reply(&compress(&mistagged), 1 << 26).is_err());
        let mut legacy = observe("pub struct Marker;\n");
        legacy.protocol_version = version;
        assert!(archkeel_store::ingest_reply(&compress(&legacy), 1 << 26).is_ok());
    }
}

/// Both files were written by `release/5.0` at `65896d117`, before Facts 15 (see the README next to them).
#[test]
fn the_current_reader_reads_frozen_facts_13_and_archive_14() {
    let facts = include_bytes!("../testdata/frozen/facts-13.reply.zlib");
    let archive_bytes = include_bytes!("../testdata/frozen/archive-14.bin");

    let reply = archkeel_store::ingest_reply(facts, 1 << 26).unwrap();
    assert_eq!(reply.reply().protocol_version, ProtocolVersion::V13);
    assert!(archkeel_store::ingest_typed(reply.reply().clone()).is_ok());

    let archive = archkeel_store::ingest_reply(archive_bytes, 1 << 26).unwrap();
    assert_eq!(archive.reply().protocol_version, ProtocolVersion::V14);
    assert!(!archive.linked());
    assert_eq!(archive.reply().facts.sections, reply.reply().facts.sections);
}

fn compress(reply: &Reply) -> Vec<u8> {
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    serde_json::to_writer(&mut encoder, reply).unwrap();
    encoder.finish().unwrap()
}

#[test]
fn rejects_a_coherent_function_target_that_differs_from_the_written_callee() {
    let reply = fixture();
    let second = symbol(&reply.facts, ".second");
    let mut forged = reply.clone();
    let call = call_at(&mut forged.facts, "first", ".run");
    assert_eq!(
        call.data.data().written_target.as_ref().unwrap().operation,
        CallOperation::FunctionPath
    );
    call_data(call)
        .written_target
        .as_mut()
        .unwrap()
        .definition_id = second.0.id.clone();
    refused(forged);

    let mut forged = reply.clone();
    let call = call_at(&mut forged.facts, "first", ".run");
    retarget(call, second, CallOperation::FunctionPath);
    refused(forged.clone());
    call_data(call_at(&mut forged.facts, "first", ".run")).expression = "second".to_owned();
    refused(forged);
}

#[test]
fn rejects_a_coherent_self_target_on_another_receiver() {
    let reply = fixture();
    let mut forged = reply.clone();
    let call = call_at(&mut forged.facts, "finish", ".example");
    assert_eq!(call.data.data().status, Status::Unresolved);
    assert!(call.data.data().written_target.is_none());
    retarget(
        call,
        symbol(&reply.facts, ".A.finish"),
        CallOperation::SelfReceiver,
    );
    let (source, declaration) = symbol(&reply.facts, ".A.open");
    let call = call_data(call);
    call.source_definition_id = Nullable::Value(source.id.clone());
    call.source_scope = declaration.qualified_name.clone();
    refused(forged);
}

#[test]
fn rejects_the_same_function_name_in_another_module() {
    let reply = observe(
        r#"
        mod a { pub fn same() {} }
        mod b { pub fn same() {} }
        fn run() { crate::a::same(); }
    "#,
    );
    let mut forged = reply.clone();
    let call = call_at(&mut forged.facts, "crate::a::same", ".run");
    let (a_same, _) = symbol(&reply.facts, ".a.same");
    assert_eq!(
        call.data
            .data()
            .written_target
            .as_ref()
            .unwrap()
            .definition_id,
        a_same.id
    );
    retarget(
        call,
        symbol(&reply.facts, ".b.same"),
        CallOperation::FunctionPath,
    );
    refused(forged);
}

#[test]
fn a_shadowed_function_name_has_written_text_without_a_target_proof() {
    let reply = observe("fn target() {}\nfn run(target: fn()) { target(); }\n");
    let mut forged = reply.clone();
    let call = call_at(&mut forged.facts, "target", ".run");
    assert_eq!(call.data.data().status, Status::Unresolved);
    assert!(call.data.data().written_target.is_none());
    retarget(
        call,
        symbol(&reply.facts, ".target"),
        CallOperation::FunctionPath,
    );
    refused(forged);
}

#[test]
fn refuses_a_different_owner_and_keeps_function_pointer_dispatch_open() {
    let reply = fixture();
    let mut forged = reply.clone();
    let call = call_at(&mut forged.facts, "finish", ".A.start");
    assert_eq!(
        call.data.data().written_target.as_ref().unwrap().operation,
        CallOperation::SelfReceiver
    );
    retarget(
        call,
        symbol(&reply.facts, ".B.finish"),
        CallOperation::SelfReceiver,
    );
    refused(forged);

    let mut forged = reply.clone();
    let call = call_at(&mut forged.facts, "f", ".run");
    assert_eq!(call.data.data().status, Status::Unresolved);
    assert!(call.data.data().targets.is_empty());
    assert!(call.data.data().written_target.is_none());
    retarget(
        call,
        symbol(&reply.facts, ".first"),
        CallOperation::FunctionPath,
    );
    refused(forged);
}
