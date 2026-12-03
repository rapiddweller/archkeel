// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;
use crate::dual_run::frame_parts::Location;
use serde_json::json;

fn receipt(root: &str, path: &str, count: usize) -> SelfTest {
    let request = serde_json::from_value(json!({
        "protocol_version": "8.0.0",
        "snapshot": {"root": root, "git_head": "head", "dirty": false},
        "scope": {"roots": ["src"], "namespace": "app"},
        "resolver": {"language": "python", "phase": "imports"}
    }))
    .unwrap();
    SelfTest {
        contract: ContractCheck::Rules(BTreeMap::new()),
        reply: ReplyCheck::Files(count),
        collect: Some(Collect::Derived {
            request,
            contract_files: [(path.to_owned(), format!("digest-{path}"))].into(),
            target: Some("individual target description".to_owned()),
        }),
    }
}

#[test]
fn system_receipt_keeps_the_first_request_and_each_contract_digest() {
    let mut system = Assembly::new("system-digest".to_owned()).parts.self_test;
    join_self_test(&mut system, receipt("/fixture", "one.json", 3)).unwrap();
    join_self_test(&mut system, receipt("/other", "two.json", 5)).unwrap();
    let published = json!(system);
    assert_eq!(published["reply"]["files"], 8);
    assert_eq!(
        published["collect"]["contract_files"],
        json!({"one.json": "digest-one.json", "two.json": "digest-two.json"})
    );
    assert_eq!(
        published["collect"]["request"]["snapshot"]["root"],
        "/fixture"
    );
    assert!(published["collect"].get("target").is_none());
}

#[test]
fn shared_evidence_coalesces_only_when_its_location_agrees() {
    let mut system = Assembly::new("digest".to_owned());
    let part = SystemPart {
        id: "p".to_owned(),
        title: "Part".to_owned(),
        config: "archkeel.toml".to_owned(),
        responsibilities: Vec::new(),
        forbidden_responsibilities: Vec::new(),
        provides: Vec::new(),
    };
    let metadata = |path: &str, line| {
        let mut metadata = Assembly::new("part".to_owned()).parts;
        metadata.locations.insert(
            "EVD-one".to_owned(),
            Location {
                path: path.to_owned(),
                line,
            },
        );
        metadata
    };
    system
        .add_metadata(&part, metadata("src/app.py", 2))
        .unwrap();
    system
        .add_metadata(&part, metadata("src/app.py", 2))
        .unwrap();
    assert_eq!(system.parts.locations.len(), 1);
    let refused = system
        .add_metadata(&part, metadata("src/app.py", 3))
        .unwrap_err();
    assert!(refused.contains("EVD-one"));
}

#[test]
fn system_premises_keep_order_and_the_last_full_stop() {
    assert_eq!(joined_premise(&[]), None);
    assert_eq!(
        joined_premise(&["First.".to_owned(), "Second.".to_owned()]).as_deref(),
        Some("First; Second.")
    );
}
