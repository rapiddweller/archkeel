// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Check call-site text, positions and digests against the observed source.

use super::*;
use archkeel_facts::envelope::Evidence;
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId};

fn check_live(facts: &Facts, root: &Path) -> Result<(), ClaimFailure> {
    let scan = crate::producers::Scan {
        root: root.to_str().unwrap(),
        exclude_tests: false,
        code_index: false,
    };
    crate::producers::check_at(facts, Some(scan))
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
    let check = |facts: &Facts| check_live(facts, &root);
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
            check_live(facts, &root).unwrap_err(),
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
