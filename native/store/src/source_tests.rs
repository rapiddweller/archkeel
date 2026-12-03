// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_facts::envelope::{EvidenceFacts, Reply};
use archkeel_facts::request::{Request, SourceKind, SourceScope};
use serde_json::json;

fn source_reply() -> Reply<EvidenceFacts> {
    serde_json::from_value(json!({
        "protocol_version": "11.0.0",
        "provider_sources": [],
        "facts": {
            "source": {"git_head": "a", "dirty": false, "scope": ["ops"], "source_digest": "a".repeat(64)},
            "inputs": [{"path": "ops/deployment.yaml", "digest": "a".repeat(64), "role": "selected"}],
            "coverage": {"selected_files": ["ops/deployment.yaml"], "files_read": 1,
                "files_parsed": 1, "full_scope": true, "gaps": []},
            "evidence": [{"id": "EVD-file", "file": "ops/deployment.yaml",
                "line": 1, "end_line": 1, "column": 0, "excerpt": "kind: Deployment"}],
            "sources": [{"id": "FILE-manifest", "kind": {"source": "manifest"}, "rel_path": "ops/deployment.yaml",
                "evidence_id": "EVD-file"}],
            "entities": [{"id": "ENT-deployment", "kind": "deployment", "source_id": "FILE-manifest",
                "evidence_id": "EVD-file"}]
        }
    }))
    .unwrap()
}

#[test]
fn a_manifest_entity_keeps_its_source_owner_without_a_language_module() {
    let request: Request<SourceKind, SourceScope> = serde_json::from_value(json!({
        "protocol_version": "9.0.0",
        "snapshot": {"root": "/repo", "git_head": "a", "dirty": false},
        "scope": {"roots": ["ops"]},
        "resolver": {"source": "manifest"}
    }))
    .unwrap();
    request.validate().unwrap();
    let mut overlapping = request.clone();
    overlapping
        .scope
        .roots
        .push("ops/deployment.yaml".to_owned());
    assert_eq!(
        overlapping.validate().err().as_deref(),
        Some("scope.roots must not overlap")
    );
    let mut language_scope = serde_json::to_value(&request).unwrap();
    language_scope["scope"]["namespace"] = json!("app");
    assert!(serde_json::from_value::<Request<SourceKind, SourceScope>>(language_scope).is_err());
    let reply = source_reply();
    let mut forged = reply.clone();
    forged.facts.entities[0].source_id = archkeel_facts::ids::FactId::new("FILE-absent");
    assert_eq!(
        crate::ingest_typed(forged).err().as_deref(),
        Some("entity needs an observed source")
    );
    let mut forged = reply.clone();
    forged.facts.entities[0].evidence_id = archkeel_facts::ids::EvidenceId::new("EVD-absent");
    assert_eq!(
        crate::ingest_typed(forged).err().as_deref(),
        Some("entity evidence disagrees with its source")
    );
    let mut forged = reply.clone();
    forged.facts.evidence[0].file = "../outside.yaml".to_owned();
    assert_eq!(
        crate::ingest_typed(forged).err().as_deref(),
        Some("source needs a selected input and file evidence")
    );
    let mut forged = reply.clone();
    forged
        .facts
        .coverage
        .selected_files
        .push("ops/other.yaml".to_owned());
    forged.facts.coverage.files_read = 2;
    forged.facts.coverage.files_parsed = 2;
    let mut input = forged.facts.inputs[0].clone();
    input.path = "ops/other.yaml".to_owned();
    forged.facts.inputs.push(input);
    let mut duplicate = forged.facts.sources[0].clone();
    duplicate.id = archkeel_facts::ids::FactId::new("FILE-duplicate");
    forged.facts.sources.push(duplicate);
    assert_eq!(
        crate::ingest_typed(forged).err().as_deref(),
        Some("duplicate source path")
    );
    let mut forged = reply.clone();
    let mut input = forged.facts.inputs[0].clone();
    input.path = "ops/other.yaml".to_owned();
    forged.facts.inputs.push(input);
    assert_eq!(
        crate::ingest_typed(forged).err().as_deref(),
        Some("selected input is outside selected coverage")
    );
    let stored = crate::ingest_typed(reply).unwrap();
    assert_eq!(request.resolver, stored.reply().facts.sources[0].kind);
    assert_eq!(
        stored.reply().facts.entities[0].kind,
        archkeel_facts::envelope::EntityKind::Deployment
    );
}

#[test]
fn an_unread_selected_source_keeps_its_gap_without_an_observed_source() {
    let mut partial = source_reply();
    partial
        .facts
        .coverage
        .selected_files
        .push("ops/unread.yaml".to_owned());
    partial.facts.coverage.full_scope = false;
    let mut gap = archkeel_facts::Record::unknown(
        archkeel_facts::ids::FactId::new("UNKNOWN-unread"),
        "unread file",
        None,
        "",
        archkeel_facts::GapFact::collection("unread file", ""),
    );
    if let archkeel_facts::GapFact::CollectionGap(data) = &mut gap.data {
        data.file = Some("ops/unread.yaml".to_owned());
    }
    partial.facts.coverage.gaps.push(gap);
    let stored = crate::ingest_typed(partial.clone()).expect("one parsed source, one unread path");
    assert_eq!(stored.reply().facts.coverage, partial.facts.coverage);
    assert_eq!(stored.reply().facts.sources.len(), 1);

    let mut missing = partial.clone();
    missing.facts.sources.clear();
    missing.facts.entities.clear();
    assert_eq!(
        crate::ingest_typed(missing).err().as_deref(),
        Some("invalid source coverage")
    );
    let mut no_gap = partial.clone();
    no_gap.facts.coverage.gaps.clear();
    assert_eq!(
        crate::ingest_typed(no_gap).err().as_deref(),
        Some("unobserved selected files require coverage gaps")
    );
    let mut corrupt = partial.clone();
    corrupt.facts.coverage.files_parsed = 2;
    corrupt.facts.coverage.files_read = 2;
    assert_eq!(
        crate::ingest_typed(corrupt).err().as_deref(),
        Some("invalid source coverage")
    );
    partial.facts.coverage.full_scope = true;
    assert_eq!(
        crate::ingest_typed(partial).err().as_deref(),
        Some("complete collection contradicts coverage gaps or counts")
    );
}
