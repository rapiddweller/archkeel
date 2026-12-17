// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;
use archkeel_facts::envelope::EvidenceFacts;
use archkeel_facts::request::{Request, SourceKind, SourceScope};
use serde_json::json;

#[test]
fn a_typed_source_producer_uses_the_neutral_collection_boundary() {
    let request: Request<SourceKind, SourceScope> = serde_json::from_value(json!({
        "protocol_version": "18.0.0",
        "source": {"root": "/repo", "git_head": "a", "dirty": false},
        "scope": {"roots": ["ops"]},
        "resolver": {"source": "manifest"}
    }))
    .unwrap();
    let reply: Reply<EvidenceFacts> = serde_json::from_value(json!({
            "protocol_version": "15.0.0",
            "provider_sources": [],
            "facts": {
                "source": {"git_head": "a", "dirty": false, "scope": ["ops"], "source_digest": "a".repeat(64)},
                "inputs": [{"path": "ops/deployment.yaml", "digest": "a".repeat(64), "role": "selected"}],
                "coverage": {"selected_files": ["ops/deployment.yaml"], "files_read": 1,
                    "files_parsed": 1, "full_scope": true, "gaps": []},
                "evidence": [{"id": "EVD-file", "file": "ops/deployment.yaml",
                    "line": 1, "end_line": 1, "column": 0, "excerpt": "kind: Deployment"}],
                "sources": [{"id": "FILE-manifest", "kind": {"source": "manifest"},
                    "rel_path": "ops/deployment.yaml", "evidence_id": "EVD-file"}],
                "entities": [{"id": "ENT-deployment", "kind": "deployment",
                    "source_id": "FILE-manifest", "evidence_id": "EVD-file"}]
            }
        }))
        .unwrap();
    reject_other_snapshot_and_scope(&request, &reply);
    check_resolution_evidence(&request, &reply);
    check_admission_and_partial_scope(request, reply);
}

fn reject_other_snapshot_and_scope(
    request: &Request<SourceKind, SourceScope>,
    reply: &Reply<EvidenceFacts>,
) {
    let mut wrong_snapshot = reply.clone();
    wrong_snapshot.facts.source.git_head = "b".to_owned();
    let refusal = Prepared::new(request.clone())
        .collect(None, move |_| Ok(wrong_snapshot), |_| Ok(()))
        .err()
        .expect("a reply for another snapshot must be refused");
    assert_eq!(refusal.part, "collector");
    assert!(refusal.reason.contains("snapshot"));
    let mut alternate_scope = reply.clone();
    alternate_scope.facts.source.scope = vec!["other".to_owned()];
    alternate_scope.facts.inputs[0].path = "other/deployment.yaml".to_owned();
    alternate_scope.facts.coverage.selected_files[0] = "other/deployment.yaml".to_owned();
    alternate_scope.facts.evidence[0].file = "other/deployment.yaml".to_owned();
    alternate_scope.facts.sources[0].rel_path = "other/deployment.yaml".to_owned();
    let refusal = Prepared::new(request.clone())
        .collect(None, move |_| Ok(alternate_scope), |_| Ok(()))
        .err()
        .expect("a reply for another scope must be refused");
    assert!(refusal.reason.contains("scope"));
    for path in [
        "other/deployment.yaml",
        "ops-other/deployment.yaml",
        "ops/../else.yaml",
        "/ops/deployment.yaml",
    ] {
        let mut outside = reply.clone();
        outside.facts.inputs[0].path = path.to_owned();
        outside.facts.coverage.selected_files[0] = path.to_owned();
        outside.facts.evidence[0].file = path.to_owned();
        outside.facts.sources[0].rel_path = path.to_owned();
        let refusal = Prepared::new(request.clone())
            .collect(None, move |_| Ok(outside), |_| Ok(()))
            .err()
            .expect("a selected file outside the requested scope must be refused");
        assert!(refusal.reason.contains("scope"), "{path}: {refusal}");
    }
}

fn check_resolution_evidence(
    request: &Request<SourceKind, SourceScope>,
    reply: &Reply<EvidenceFacts>,
) {
    let mut outside_evidence = reply.clone();
    let mut input = outside_evidence.facts.inputs[0].clone();
    input.path = "other/secret.yaml".to_owned();
    input.role = archkeel_facts::envelope::Role::Resolution;
    outside_evidence.facts.inputs.push(input);
    let mut site = outside_evidence.facts.evidence[0].clone();
    site.id = archkeel_facts::ids::EvidenceId::new("EVD-secret");
    site.file = "other/secret.yaml".to_owned();
    outside_evidence.facts.evidence.push(site);
    assert!(archkeel_admission::ingest_typed(outside_evidence.clone()).is_ok());
    let refusal = Prepared::new(request.clone())
        .collect(None, move |_| Ok(outside_evidence), |_| Ok(()))
        .err()
        .expect("evidence outside the requested scope must be refused");
    assert!(refusal.reason.contains("scope"));
    let mut inside_evidence = reply.clone();
    let mut input = inside_evidence.facts.inputs[0].clone();
    input.path = "ops/other.yaml".to_owned();
    input.role = archkeel_facts::envelope::Role::Resolution;
    inside_evidence.facts.inputs.push(input);
    let mut site = inside_evidence.facts.evidence[0].clone();
    site.id = archkeel_facts::ids::EvidenceId::new("EVD-other");
    site.file = "ops/other.yaml".to_owned();
    inside_evidence.facts.evidence.push(site);
    Prepared::new(request.clone())
        .collect(None, move |_| Ok(inside_evidence), |_| Ok(()))
        .expect("resolution evidence within the scope must remain usable");
}

fn check_admission_and_partial_scope(
    request: Request<SourceKind, SourceScope>,
    reply: Reply<EvidenceFacts>,
) {
    let mut forged = reply.clone();
    forged.facts.entities[0].source_id = archkeel_facts::ids::FactId::new("FILE-absent");
    let refusal = Prepared::new(request.clone())
        .collect(None, move |_| Ok(forged), |_| Ok(()))
        .err()
        .unwrap();
    assert_eq!(refusal.part, "collector");
    assert!(refusal
        .reason
        .starts_with("admission refuses the reply of the collector: "));
    assert!(refusal.reason.contains("entity needs an observed source"));
    let (admitted, _, _) = Prepared::new(request.clone())
        .collect(None, move |_| Ok(reply), |_| Ok(()))
        .unwrap();
    assert!(admitted.linked());
    assert_eq!(admitted.facts().sources.len(), 1);
    assert_eq!(
        admitted.facts().entities[0].source_id.as_str(),
        "FILE-manifest"
    );
    let mut partial = admitted.reply().clone();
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
    let (stored_partial, _, _) = Prepared::new(request.clone())
        .collect(None, move |_| Ok(partial), |_| Ok(()))
        .expect("a valid partial scope must remain usable");
    assert!(!stored_partial.facts().coverage.full_scope);
    let mut invalid = request;
    invalid.scope.roots.clear();
    let refusal = Prepared::new(invalid)
        .collect(
            None,
            |_| -> Result<Reply<EvidenceFacts>, Refusal> {
                Err(refused("collector", "invalid request started the producer"))
            },
            |_| Ok(()),
        )
        .err()
        .unwrap();
    assert_eq!(refusal.part, "collector");
    assert!(refusal
        .reason
        .contains("scope.roots must be a nonempty array"));
}
