// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Each supported system part is evaluated once without losing a held Rust failure.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde_json::{json, Value};

use super::tests::{copy, fixture_repository, request};

fn write(root: &Path, path: &str, body: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

#[test]
#[ignore = "requires compiler facts; run with ARCHKEEL_ALLOW_BUILD=1"]
fn paired_held_failure_system_parts_once() {
    let root = fixture_repository("paired-held-fail", "P-rust-story");
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/Q-approved-window");
    copy(&fixture, &root.join("q"));
    write(
        &root,
        "q/archkeel.toml",
        "[scan]\nlanguage = \"python\"\nroots = [\"q/src\"]\nnamespace = \"app\"\n\
         contract = \"q/architecture-contract.json\"\n",
    );
    let part = |id, config| {
        json!({
            "id": id, "title": id, "config": config,
            "responsibilities": ["Check this part."],
            "forbidden_responsibilities": ["Check the other part."],
            "provides": ["The part service."]
        })
    };
    write(
        &root,
        "system.json",
        &json!({
            "schema_version": "archkeel-system-contract-1", "kind": "system",
            "title": "Pair",
            "parts": [part("held", "archkeel.toml"), part("python", "q/archkeel.toml")],
            "interfaces": [], "rules": []
        })
        .to_string(),
    );
    let mut asked = request(&root);
    asked["config"] = json!("system.json");
    super::system_scan::take_part_rule_executions();
    let before = archkeel_eval::rule_execution_count();
    let answered = crate::scan_answer(asked.to_string().as_bytes()).unwrap();
    let frame = Value::Object(answered.frame);
    assert_eq!(frame["outcome"], "completed", "{frame}");
    let declared = frame["self_test"]["contract"]["rules"].as_object().unwrap();
    let parts = frame["system"]["parts"].as_array().unwrap();
    assert_eq!(parts.len(), 2);
    let observed = super::system_scan::take_part_rule_executions();
    assert_eq!(observed.len(), parts.len());
    for (part, (id, counts)) in parts.iter().zip(&observed) {
        assert_eq!(part["id"].as_str(), Some(id.as_str()));
        let expected: BTreeMap<_, _> = part["rules"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|rule| {
                let name = rule.as_str().unwrap();
                declared.contains_key(name).then_some((name.to_owned(), 1))
            })
            .collect();
        assert!(!expected.is_empty(), "{id}");
        assert_eq!(*counts, expected, "{id}");
    }
    assert_eq!(
        archkeel_eval::rule_execution_count() - before,
        declared.len()
    );
    assert_eq!(frame["status"], "FAIL");
    assert_eq!(parts[0]["status"], "FAIL");
    assert!(parts[1]["status"].is_string());
    let rule = "RESERVATION-NO-STOCK";
    assert_eq!(
        frame["rules"][rule],
        json!(["forbidden_dependency", "FAIL"])
    );
    let holds = frame["rule_holds"][rule].as_array().unwrap();
    assert!(holds.iter().any(|row| row["reason"].as_str().is_some_and(
        |why| why.contains("rust_type_reach is declared but has no approved decision")
    )));
    let finding = &frame["details"][rule][0];
    assert_eq!(finding["fact_ids"], json!(["SITE-12b092a0fa92d7ce"]));
}
