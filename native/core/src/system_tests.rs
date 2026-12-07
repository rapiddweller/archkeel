// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;
use crate::dual_run::frame_parts::Location;
use serde_json::json;

#[test]
fn whole_part_gaps_keep_rule_gaps_before_and_after_them() {
    use archkeel_facts::reason::GapKind;
    let mut system = Assembly::new("system-digest".to_owned());
    for (part, subject, whole) in [
        ("one", "RULE-1", false),
        ("two", "the whole contract", true),
        ("three", "the whole contract", true),
        ("four", "RULE-4", false),
    ] {
        let reason = format!("gap in {part}");
        let kind = if whole {
            GapKind::ContractRefused
        } else {
            GapKind::Other
        };
        let rules = if whole {
            RuleReasons::All(reason.clone())
        } else {
            RuleReasons::Each(BTreeMap::from([(subject.to_owned(), reason.clone())]))
        };
        system
            .add_gaps(
                part,
                rules,
                &mut vec![crate::baseline_frame::GapRow {
                    part: None,
                    kind,
                    subject: subject.to_owned(),
                    reason,
                    action: None,
                }],
            )
            .unwrap();
    }
    let gaps = json!(system.parts.gaps);
    assert_eq!(
        gaps,
        json!([
            {"kind": "other", "subject": "RULE-1", "reason": "gap in one"},
            {"kind": "contract_refused", "subject": "the whole contract", "reason": "gap in two", "part": "two"},
            {"kind": "contract_refused", "subject": "the whole contract", "reason": "gap in three", "part": "three"},
            {"kind": "other", "subject": "RULE-4", "reason": "gap in four"}
        ])
    );
    assert_eq!(
        json!(system.unsupported),
        json!({"RULE-1": "gap in one", "RULE-4": "gap in four"})
    );
    assert_eq!(
        json!(system.parts.unsupported.parts),
        json!({"two": "gap in two", "three": "gap in three"})
    );
}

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
        parts: Vec::new(),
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
                ..Location::default()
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
