// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use std::fs;
use std::path::Path;

use archkeel_facts::data::{CallData, CallableData};
use archkeel_facts::envelope::{Facts, ProtocolVersion, Reply};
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
    let stored = archkeel_store::ingest_typed(reply).unwrap();
    assert!(crate::run::check(&stored.reply().facts).is_err());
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
