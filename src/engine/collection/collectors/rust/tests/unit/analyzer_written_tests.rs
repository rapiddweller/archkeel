// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! rust-analyzer confirms or contradicts the target of a written path. It never replaces it.

use archkeel_facts::envelope::SourceCallCandidate;
use archkeel_facts::vocab::Status;
use archkeel_facts::{CallFact, CommonData, Record};

use super::super::{query::Answer, Worked};
use super::{index, BASE, PRODUCER};
use crate::builder::Builder;

const SOURCE: &str = "fn first() {}\nfn second() {}\npub fn run() { first(); }\n";

/// The call to `first` after an answer that names `local` definitions and `outside` others.
fn answered(local: &[&str], outside: usize) -> (Record<CallFact>, Vec<SourceCallCandidate>) {
    let facts = index(
        &[("crates/Cargo.toml", BASE), ("crates/src/lib.rs", SOURCE)],
        None,
    );
    let mut builder = Builder::default();
    builder.calls.extend(facts.calls);
    builder.symbols.extend(facts.symbols);
    for evidence in facts.evidence {
        builder
            .evidence
            .insert(evidence.id.as_str().to_owned(), evidence);
    }
    assert_eq!(builder.calls.len(), 1);
    assert!(builder.calls[0].payload().data().written_target.is_some());
    let site = builder.written_call_index().0.into_keys().next().unwrap();
    let local = builder
        .definition_anchors()
        .keys()
        .filter(|key| local.contains(&key.3))
        .map(|&(file, line, column, name)| ((file.to_owned(), line, column), name.to_owned()))
        .collect();
    builder.measure_navigation(Ok(Worked {
        library: true,
        answers: vec![Answer {
            site,
            local,
            outside,
        }],
    }));
    (builder.calls.remove(0), builder.navigation)
}

#[test]
fn the_same_definition_keeps_the_written_target() {
    let (call, candidates) = answered(&["first"], 0);
    let data = call.payload().data();
    assert_eq!(data.status, Status::Resolved);
    assert_eq!(data.reason, None);
    let written = data.written_target.as_ref().unwrap();
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].declaration_id, written.definition_id);
}

#[test]
fn no_definition_does_not_contradict_the_written_target() {
    let (call, candidates) = answered(&[], 0);
    let data = call.payload().data();
    assert!(data.written_target.is_some());
    assert_eq!(data.status, Status::Resolved);
    assert!(candidates.is_empty());
}

/// Report opens this call: `a_link_to_another_declaration_opens_a_call_with_its_own_target`.
#[test]
fn another_function_reaches_report_next_to_the_written_target() {
    let (call, candidates) = answered(&["second"], 0);
    let written = call.payload().data().written_target.as_ref().unwrap();
    assert_eq!(candidates.len(), 1);
    assert_ne!(candidates[0].declaration_id, written.definition_id);
}

#[test]
fn each_contradiction_without_one_declaration_opens_the_call_and_names_its_cause() {
    let several = "several definitions";
    for (local, outside, cause, linked) in [
        (&[][..], 1, "definition outside the scanned files", 0),
        (&["first"][..], 1, several, 0),
        (&["first", "second"][..], 0, several, 2),
    ] {
        let (call, candidates) = answered(local, outside);
        let data = call.payload().data();
        assert_eq!(data.status, Status::Unresolved, "{cause}");
        assert!(data.written_target.is_none(), "{cause}");
        assert!(data.targets.is_empty() && data.target_evidence_ids.is_none());
        assert_eq!(data.candidate_count, 0);
        assert_eq!(data.reason, Some(format!("{PRODUCER}: {cause}")));
        assert_eq!(call.evidence_ids.len(), 1);
        // Two candidates for one call are ambiguous: no query links them.
        assert_eq!(candidates.len(), linked, "{cause}");
    }
}
