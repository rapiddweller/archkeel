// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The hygiene of a run (AD-466): a gap for an unread document, a named row for each defect
//! and for each family that applies and is not ported, and nothing for a clean contract.

use std::collections::BTreeSet;
use std::fs;

use archkeel_facts::reason::GapKind;
use archkeel_model::{Input, Reason, Unsupported};
use serde_json::{json, Value};

use super::check;
use crate::contract::{answer, ContractInput};
use crate::provenance::Documents;
use crate::scan::tests::{fixture_repository, request};

const PAGE: &str = "# Page\n<!-- archkeel-component-graph -->\n```mermaid\nflowchart LR\n```\n";

#[test]
fn construct_hygiene_and_the_ruling_share_each_assessment() {
    let root = fixture_repository("construct-once", "S-python-open-contract");
    let path = root.join("architecture-contract.json");
    let mut contract: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    contract["rules"] = json!([("NO-ASSERT", "assert"), ("NO-SETATTR", "setattr")].map(
        |(id, construct)| rule(
            id,
            "forbidden_construct",
            json!({
                "source": "app", "constructs": [construct],
                "allowed_sources": ["app.service"], "exact_sources": []
            })
        )
    ));
    fs::write(path, contract.to_string()).unwrap();
    fs::write(root.join("src/app/client.py"), "assert True\nf = setattr\n").unwrap();

    let before = archkeel_eval::construct_assessment_count();
    let scan = crate::scan_answer(request(&root).to_string().as_bytes()).unwrap();
    let frame = Value::Object(scan.frame);
    assert_eq!(
        archkeel_eval::construct_assessment_count() - before,
        2,
        "{frame}"
    );
    assert_eq!(frame["rules"]["NO-ASSERT"][1], "FAIL");
    assert_eq!(frame["rules"]["NO-SETATTR"][1], "UNKNOWN");
    let checks = frame["unsupported"]["rules"].as_object().unwrap();
    let unused: Vec<_> = checks
        .keys()
        .filter(|id| id.starts_with("hygiene:unused_allowance:"))
        .collect();
    assert_eq!(unused.len(), 1, "{checks:?}");
    assert!(unused[0].contains("/rules/0/allowed_sources/0:NO-ASSERT"));
}

fn component(label: &str, requires: &[&str]) -> Value {
    let entries: Vec<Value> = requires
        .iter()
        .map(|target| json!({"component": target, "rationale": "Load the orders.", "through": []}))
        .collect();
    json!({"id": format!("C-{label}"), "label": label,
           "packages": [format!("app.{label}")], "responsibilities": ["Own it."],
           "forbidden_responsibilities": [], "provenance": ["d.md"], "decided_by": "architect",
           "requires": entries})
}

fn rule(id: &str, kind: &str, extra: Value) -> Value {
    let mut item = json!({"id": id, "kind": kind, "rationale": "Keep the layers apart.",
                          "provenance": ["d.md"], "decided_by": "architect"});
    if let (Some(map), Value::Object(more)) = (item.as_object_mut(), extra) {
        map.extend(more);
    }
    item
}

fn bytes(components: Vec<Value>, rules: Vec<Value>, declarations: Option<Value>) -> Vec<u8> {
    let mut value = json!({"schema_version": "3.14.0", "components": components, "rules": rules});
    if let (Some(map), Some(declarations)) = (value.as_object_mut(), declarations) {
        map.insert("declarations".to_owned(), declarations);
    }
    serde_json::to_vec(&value).unwrap_or_default()
}

fn hygiene(bytes: Vec<u8>, documents: &Documents) -> super::Found {
    let usable = answer(ContractInput::root(bytes)).1;
    let missing = Reason::MissingInput(Input::Reply);
    check(
        documents,
        usable.as_ref(),
        Err(missing),
        "app",
        &[],
        "architecture-contract.json",
        false,
    )
}

#[test]
fn a_clean_contract_adds_nothing() {
    let documents = Documents::of(&[("d.md", Some(PAGE))]);
    let rules = vec![rule("R", "complete_requires", json!({}))];
    let found = hygiene(bytes(vec![component("a", &[])], rules, None), &documents);
    assert!(found.rules.is_empty(), "{found:?}");
}

#[test]
fn an_unread_document_holds_the_provenance_check() {
    let documents = Documents::of(&[("d.md", None)]);
    let found = hygiene(
        bytes(vec![component("a", &[])], Vec::new(), None),
        &documents,
    );
    let reason = &found.rules["hygiene:provenance:architecture-contract.json"];
    assert_eq!(
        archkeel_model::gap_kind(reason),
        GapKind::ReferenceProvenance
    );
    assert!(reason.to_string().contains("d.md"), "{reason}");
}

#[test]
fn an_interface_rule_and_a_compat_declaration_name_their_families() {
    let documents = Documents::of(&[("d.md", Some(PAGE))]);
    let rules = vec![
        rule("R", "complete_requires", json!({})),
        rule("I", "interface_boundary", json!({})),
    ];
    let compat = json!({"compat": [{"module": "app.a.old", "target": "app.a.new",
                                    "lifetime": "migration"}]});
    let found = hygiene(
        bytes(vec![component("a", &[])], rules, Some(compat)),
        &documents,
    );
    let gaps: BTreeSet<&str> = found.rules.keys().map(String::as_str).collect();
    assert!(
        gaps.contains("hygiene:interface:architecture-contract.json"),
        "{gaps:?}"
    );
    assert!(
        gaps.contains("hygiene:compatibility:architecture-contract.json"),
        "{gaps:?}"
    );
    assert!(found
        .rules
        .values()
        .all(|reason| matches!(reason, Reason::Unsupported(Unsupported::Hygiene(_)))));
}

#[test]
fn provenance_text_normalizes_newlines_and_refuses_invalid_utf8() {
    assert_eq!(super::text(b"a\r\nb\rc\n").as_deref(), Some("a\nb\nc\n"));
    assert_eq!(super::text(&[0xff, 0xfe]), None);
}

#[test]
fn only_a_path_in_normal_form_is_read() {
    use crate::provenance::normal;
    for path in ["docs/a.md", "a.md", "docs/100%25.md", "docs/.hidden.md"] {
        assert!(normal(path), "{path}");
    }
    for path in [
        "",
        "/docs/a.md",
        "docs/../docs/a.md",
        "../a.md",
        "docs/./a.md",
        "./a.md",
        "docs//a.md",
        "docs/a.md/",
        "docs\\a.md",
        "C:/docs/a.md",
        "docs/a.md:stream",
        "docs/a\0.md",
    ] {
        assert!(!normal(path), "{path}");
    }
}
