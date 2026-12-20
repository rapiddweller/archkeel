// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use std::fs;
use std::path::Path;

use archkeel_facts::data::{CallData, CallableData};
use archkeel_facts::envelope::{Evidence, Facts, Profile, ProtocolVersion, Reply};
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId};
use archkeel_facts::nested::{CallOperation, WrittenCallTarget};
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::Status;
use archkeel_facts::{CallFact, CommonData, Record, Section, SymbolFact};

use super::repository;
use crate::observations::ClaimFailure;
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
fn a_written_target_cannot_change_its_producer() {
    let mut reply = fixture();
    reply.facts.profile = Profile::Dart;
    assert_eq!(
        crate::producer::check_at(&reply.facts, None),
        Err(ClaimFailure::UnregisteredWrittenTarget)
    );
    assert_eq!(
        crate::run::check(&reply.facts).unwrap_err(),
        "unregistered written call target"
    );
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
    let proof = call.payload().data().written_target.as_ref().unwrap();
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
        .find_map(|row| match row.payload() {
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
            let call = row.payload().data();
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
        definition_id: target.fact_id().clone(),
        expression_evidence_id,
        source_root: call.source_module.clone(),
        operation,
    });
}

fn refused(reply: Reply) {
    let stored = archkeel_admission::ingest_reply(&compress(&reply), 1 << 26).unwrap();
    assert!(crate::run::check(stored.facts()).is_err());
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
    let row = rows.find(|row| row.fact_id() == call_id).unwrap();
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
    let (id, anchor) = (row.fact_id().clone(), row.evidence_ids[0].clone());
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
    let check = |facts: &Facts| crate::producer::check_at(facts, Some((root_path, false, false)));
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

    let stored = archkeel_admission::ingest_reply(&compress(&alternate), 1 << 26).unwrap();
    assert_eq!(
        check(stored.facts()).unwrap_err(),
        ClaimFailure::Producer {
            profile: Profile::Rust,
            reason: "Rust call source digest changed: src/lib.rs".to_owned()
        }
    );
    let refusal = crate::run::collect_timed(None, || Ok(alternate.clone()), check)
        .err()
        .expect("an admitted reply with a stale source must not reach the caller");
    assert_eq!(refusal.part, "collector");
    assert_eq!(
        refusal.reason,
        "admission refuses the reply of the collector: Rust call source digest changed: src/lib.rs"
    );
    alternate.facts.inputs = observed.facts.inputs.clone();
    alternate.facts.source.source_digest = observed.facts.source.source_digest.clone();
    let stored = archkeel_admission::ingest_reply(&compress(&alternate), 1 << 26).unwrap();
    assert_eq!(
        check(stored.facts()).unwrap_err(),
        ClaimFailure::Producer {
            profile: Profile::Rust,
            reason: "Rust call source differs at src/lib.rs:3".to_owned()
        }
    );
}

#[test]
fn rejects_a_rehashed_excerpt_with_the_same_normalized_name_and_position() {
    let mut forged = observe("fn first() {}\nfn run() { first (); }\n");
    let row = call_at(&mut forged.facts, "first", ".run");
    assert!(row.payload().data().written_target.is_some());
    let (id, anchor) = (row.fact_id().clone(), row.evidence_ids[0].clone());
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
        assert!(row.payload().data().written_target.is_some());
        let (id, anchor) = (row.fact_id().clone(), row.evidence_ids[0].clone());
        let anchor = forged
            .facts
            .evidence
            .iter_mut()
            .find(|site| site.id == anchor)
            .unwrap();
        let column = i64::try_from(anchor.excerpt.rfind("first(").unwrap()).unwrap();
        anchor.column = column + 5;
        forge_operation(&mut forged.facts, &id, "first(", column);
        let stored = archkeel_admission::ingest_reply(&compress(&forged), 1 << 26).unwrap();
        let facts = stored.facts();
        crate::run::check(facts).unwrap();
        assert_eq!(
            crate::producer::check_at(facts, Some((root.to_str().unwrap(), false, false)))
                .unwrap_err(),
            ClaimFailure::Producer {
                profile: Profile::Rust,
                reason: "Rust call has no matching syntax at src/lib.rs:2".to_owned()
            }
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

/// A reply with another protocol version is refused: the reader accepts Facts 15 only (AD-3429).
#[test]
fn a_reply_with_an_older_protocol_version_is_refused() {
    let reply = fixture();
    assert_eq!(reply.protocol_version, ProtocolVersion::V15);
    assert!(archkeel_admission::ingest_typed(reply.clone()).is_ok());
    for old in ["11.0.0", "12.0.0", "13.0.0", "14.0.0", "16.0.0"] {
        let mut value = serde_json::to_value(&reply).unwrap();
        value["protocol_version"] = serde_json::json!(old);
        let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        serde_json::to_writer(&mut encoder, &value).unwrap();
        assert!(
            archkeel_admission::ingest_reply(&encoder.finish().unwrap(), 1 << 26).is_err(),
            "{old}"
        );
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
        call.payload()
            .data()
            .written_target
            .as_ref()
            .unwrap()
            .operation,
        CallOperation::FunctionPath
    );
    call_data(call)
        .written_target
        .as_mut()
        .unwrap()
        .definition_id = second.0.fact_id().clone();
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
    assert_eq!(call.payload().data().status, Status::Unresolved);
    assert!(call.payload().data().written_target.is_none());
    retarget(
        call,
        symbol(&reply.facts, ".A.finish"),
        CallOperation::SelfReceiver,
    );
    let (source, declaration) = symbol(&reply.facts, ".A.open");
    let call = call_data(call);
    call.source_definition_id = Nullable::Value(source.fact_id().clone());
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
        call.payload()
            .data()
            .written_target
            .as_ref()
            .unwrap()
            .definition_id,
        *a_same.fact_id()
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
    assert_eq!(call.payload().data().status, Status::Unresolved);
    assert!(call.payload().data().written_target.is_none());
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
        call.payload()
            .data()
            .written_target
            .as_ref()
            .unwrap()
            .operation,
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
    assert_eq!(call.payload().data().status, Status::Unresolved);
    assert!(call.payload().data().targets.is_empty());
    assert!(call.payload().data().written_target.is_none());
    retarget(
        call,
        symbol(&reply.facts, ".first"),
        CallOperation::FunctionPath,
    );
    refused(forged);
}
