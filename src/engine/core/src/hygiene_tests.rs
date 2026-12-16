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
use crate::contract::load;
use crate::engine::tests::nodes_of;
use crate::provenance::Documents;
use crate::scan::tests::{fixture_repository, request};

const PAGE: &str = "# Page\n<!-- archkeel-component-graph -->\n```mermaid\nflowchart LR\n```\n";

#[test]
fn construct_hygiene_and_the_ruling_share_each_assessment() {
    let root = fixture_repository("construct-once", "S-python-open-contract");
    let path = root.join(".archkeel.json");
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
    contract["rules"].as_array_mut().unwrap().insert(
        0,
        rule(
            "SIZE",
            "limit",
            json!({"source":{"include":["src/**/*.py"]},"effect":"measure","metric": "physical_lines", "unit": "file", "max":400}),
        ),
    );
    fs::write(path, contract.to_string()).unwrap();
    fs::write(root.join("src/app/client.py"), "assert True\nf = setattr\n").unwrap();

    let before = archkeel_eval::testing::construct_assessment_count();
    let scan = crate::scan_answer(request(&root).to_string().as_bytes()).unwrap();
    let frame = scan.frame.json();
    assert_eq!(
        archkeel_eval::testing::construct_assessment_count() - before,
        7, // Two declared checks. A prefix waiver cannot replace any of the five defaults.
        "{frame}"
    );
    assert_eq!(frame["rules"]["NO-ASSERT"][1], "FAIL");
    assert_eq!(frame["rules"]["NO-SETATTR"][1], "UNKNOWN");
    assert_eq!(frame["rules"]["PYTHON-DEFAULT/app/setattr"][1], "UNKNOWN");
    let checks = frame["unsupported"]["rules"].as_object().unwrap();
    let unused: Vec<_> = checks
        .keys()
        .filter(|id| id.starts_with("hygiene:unused_allowance:"))
        .collect();
    assert_eq!(unused.len(), 1, "{checks:?}");
    assert!(unused[0].contains("/rules/1/allowed_sources/0:NO-ASSERT"));
}

fn rule(id: &str, kind: &str, extra: Value) -> Value {
    let mut item = json!({"id": id, "kind": kind, "rationale": "Keep the layers apart.",
                          "provenance": ["d.md"], "decided_by": "architect"});
    if let (Some(map), Value::Object(more)) = (item.as_object_mut(), extra) {
        map.extend(more);
    }
    item
}

/// A tree of one root node with the `rules` and the `declarations`.
fn tree(rules: Vec<Value>, declarations: Option<Value>) -> crate::engine::tests::Nodes {
    let mut root = archkeel_contract::testing::node("app");
    root["rules"] = json!(rules);
    if let Some(declarations) = declarations {
        root["declarations"] = declarations;
    }
    nodes_of(&[("", root)])
}

fn hygiene(nodes: crate::engine::tests::Nodes, documents: &Documents) -> super::Found {
    let usable = load(nodes).ok();
    let missing = Reason::MissingInput(Input::Reply);
    check(
        documents,
        usable.as_ref(),
        Err(missing),
        &["app".to_owned()],
        &[],
        ".archkeel.json",
    )
}

#[test]
fn a_clean_contract_adds_nothing() {
    let documents = Documents::of(&[("d.md", Some(PAGE))]);
    let rules = vec![rule("R", "complete_requires", json!({}))];
    let found = hygiene(tree(rules, None), &documents);
    // A directory contract reads the public owners from the model; this run has none, so the family is named.
    let gaps: BTreeSet<&str> = found.rules.keys().map(String::as_str).collect();
    assert_eq!(
        gaps,
        BTreeSet::from(["hygiene:reference:.archkeel.json"]),
        "{found:?}"
    );
}

#[test]
fn an_unread_document_holds_the_provenance_check() {
    let documents = Documents::of(&[("d.md", None)]);
    let rules = vec![rule("R", "complete_requires", json!({}))];
    let found = hygiene(tree(rules, None), &documents);
    let reason = &found.rules["hygiene:provenance:.archkeel.json"];
    assert_eq!(
        archkeel_model::gap_kind(reason),
        GapKind::ReferenceProvenance
    );
    assert!(reason.to_string().contains("d.md"), "{reason}");
}

#[test]
fn only_a_binding_interface_rule_requires_lifecycle_evidence() {
    let documents = Documents::of(&[("d.md", Some(PAGE))]);
    for (effect, held) in [("warn", false), ("enforce", true)] {
        let boundary = rule("I", "interface_boundary", json!({"effect":effect}));
        let nodes = tree(vec![boundary], None);
        assert!(load(nodes.clone()).is_ok());
        let found = hygiene(nodes, &documents);
        assert_eq!(
            found.rules.contains_key("hygiene:interface:.archkeel.json"),
            held
        );
    }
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
    let found = hygiene(tree(rules, Some(compat)), &documents);
    let gaps: BTreeSet<&str> = found.rules.keys().map(String::as_str).collect();
    assert!(
        gaps.contains("hygiene:interface:.archkeel.json"),
        "{gaps:?}"
    );
    assert!(
        gaps.contains("hygiene:compatibility:.archkeel.json"),
        "{gaps:?}"
    );
    assert!(found
        .rules
        .values()
        .all(|reason| matches!(reason, Reason::Unsupported(Unsupported::Hygiene(_)))));
}

#[test]
fn provenance_text_refuses_invalid_utf8() {
    assert_eq!(super::text(b"a\r\nb"), Some("a\r\nb"));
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

#[test]
fn a_missing_model_holds_only_binding_declarations_in_verification() {
    let rules = vec![
        rule(
            "WARN",
            "limit",
            json!({"effect":"warn","source":{"include":["src/**"]},"metric": "physical_lines", "unit": "file", "max":100}),
        ),
        rule("REQ", "complete_requires", json!({})),
    ];
    let usable = load(tree(rules, None)).ok().unwrap();
    let rows = archkeel_eval::evaluate_verification(archkeel_eval::VerificationRequest {
        model: Err((
            &Reason::MissingInput(Input::Reply),
            Some((&usable.root, &Default::default())),
        )),
        tree_hold: None,
        test_scope: None,
        uml: None,
        fixed: None,
        window_reviews: None,
    });
    assert_eq!(
        rows.rules()
            .iter()
            .map(|row| row.rule())
            .collect::<Vec<_>>(),
        ["REQ"]
    );
    assert_eq!(
        rows.engineering().err(),
        Some(&Reason::MissingInput(Input::Reply))
    );
}
