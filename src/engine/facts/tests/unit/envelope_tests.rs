// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use serde_json::{json, Value};

use super::{Coverage, Dirty, FileFact, Reply, Target};

#[test]
fn coverage_requires_the_selected_inventory_to_be_parsed() {
    let selected = vec!["a.py".to_owned(), "b.py".to_owned()];
    assert!(Coverage::of((2, 2), selected.clone(), vec![]).full_scope);
    assert!(!Coverage::of((2, 1), selected.clone(), vec![]).full_scope);
    assert!(!Coverage::of((1, 1), selected.clone(), vec![]).full_scope);
    assert!(!Coverage::of((1, 2), selected.clone(), vec![]).full_scope);
    assert!(!Coverage::of((2, 3), selected.clone(), vec![]).full_scope);
    let gap = crate::Record::unknown(
        crate::ids::FactId::new("UNKNOWN-1"),
        "unparsed",
        None,
        "",
        crate::GapFact::collection("unparsed", ""),
    );
    assert!(!Coverage::of((2, 1), selected, vec![gap]).full_scope);
    assert!(Coverage::of((0, 0), vec![], vec![]).full_scope);
    assert!(!Coverage::of((0, 0), vec!["a.py".to_owned()], vec![]).full_scope);
}

#[test]
fn an_older_file_without_a_class_receipt_remains_unread() {
    let file = FileFact::of(
        ("src/a.py", "app.a"),
        false,
        None,
        "E-1".to_owned(),
        crate::envelope::Publication::ModuleExports,
    );
    let value = serde_json::to_value(file).unwrap();
    assert!(value.get("class_inventory_empty").is_none());
    let read: FileFact = serde_json::from_value(value).unwrap();
    assert_eq!(read.class_inventory_empty, None);
}

fn reply() -> Value {
    json!({
        "protocol_version": "15.0.0",
        "provider_sources": [],
        "facts": {
            "profile": "archkeel-typescript-imports",
            "validation": {"registered": [], "interface": "nothing",
                           "standard_library": "archkeel-typescript-imports"},
            "adapter": {"name": "archkeel-typescript-imports", "version": "1", "code_digest": "0"},
            "runtime": {"name": "rust", "version": "1.88.0", "required": null,
                        "requirement_state": "declared"},
            "source": {"git_head": "a", "dirty": "unknown", "source_digest": "0", "scope": []},
            "capabilities": {"sections": ["imports", "unknowns"], "resolution_features": [],
                             "constructs": []},
            "inputs": [{"path": "src/a.ts", "digest": "0", "role": "selected"}],
            "files": [],
            "imports": [{"kind": "builtin", "import_id": "IMP-1", "name": "fs"}],
            "sections": [{"name": "imports", "records": []}, {"name": "unknowns", "records": []}],
            "coverage": {"selected_files": [], "files_read": 0, "files_parsed": 0,
                         "full_scope": true, "gaps": []},
            "evidence": [],
            "uncertain_reexports": [],
            "type_shapes": [],
            "state": {"classes": [], "functions": []},
            "candidate_evidence": [],
            "provider_bindings": []
        }
    })
}

#[test]
fn a_reply_envelope_decodes_and_encodes_equal() -> Result<(), serde_json::Error> {
    let decoded: Reply = serde_json::from_value(reply())?;
    assert_eq!(
        decoded.facts.source.dirty,
        Dirty::Unknown(super::UnknownDirty::Unknown)
    );
    assert!(matches!(decoded.facts.imports[0], Target::Builtin { .. }));
    assert_eq!(serde_json::to_value(&decoded)?, reply());
    Ok(())
}

#[test]
fn shared_source_facts_keep_their_wire_bytes() {
    let decoded: Reply = serde_json::from_value(reply()).unwrap();
    assert_eq!(
        serde_json::to_string(&decoded.facts.source).unwrap(),
        r#"{"dirty":"unknown","git_head":"a","scope":[],"source_digest":"0"}"#
    );
    assert_eq!(
        serde_json::to_string(&decoded.facts.inputs[0]).unwrap(),
        r#"{"digest":"0","path":"src/a.ts","role":"selected"}"#
    );
    assert_eq!(
        serde_json::to_string(&decoded.facts.coverage).unwrap(),
        r#"{"files_parsed":0,"files_read":0,"full_scope":true,"gaps":[],"selected_files":[]}"#
    );
}

#[test]
fn an_unknown_key_is_a_decode_error() {
    let mut value = reply();
    value["facts"]["coverage"]["extra"] = json!(1);
    assert!(serde_json::from_value::<Reply>(value).is_err());
}

#[test]
fn a_part_that_no_reader_types_must_be_empty() {
    for (part, entry) in [
        ("type_shapes", json!({"expression": "x", "shape": {}})),
        ("candidate_evidence", json!({})),
        ("provider_bindings", json!({})),
    ] {
        let mut value = reply();
        value["facts"][part] = json!([entry]);
        let error = serde_json::from_value::<Reply>(value)
            .err()
            .map(|e| e.to_string());
        assert!(
            error.is_some_and(|text| text.contains("does not read")),
            "{part}"
        );
    }
    let mut value = reply();
    value["facts"]["state"]["classes"] = json!([{}]);
    assert!(serde_json::from_value::<Reply>(value).is_err());
}

#[test]
fn a_protocol_before_8_is_not_a_compressed_reply() {
    let mut value = reply();
    value["protocol_version"] = json!("3.0.0");
    assert!(serde_json::from_value::<Reply>(value).is_err());
}

#[test]
fn exact_evidence_preserves_long_line_and_newlines() {
    let long = format!("{}target();", " ".repeat(450));
    let exact = super::Evidence::at("a.rs", 2, 2, 450, &long);
    assert_eq!(exact.excerpt, long);
    let multi = "fn f(\n    a: i32,\n) {}";
    assert_eq!(super::Evidence::at("a.rs", 1, 3, 0, multi).excerpt, multi);
}

#[test]
fn diagnostic_keeps_short_indented_and_empty_lines() {
    assert_eq!(
        super::Evidence::diagnostic("a.ts", 1, 1, 0, "", 0).excerpt,
        ""
    );
    let indented = "    const x = 1;";
    let row = super::Evidence::diagnostic("a.ts", 1, 1, 4, indented, 4);
    assert_eq!(row.excerpt, indented);
    assert_eq!(row.id, super::Evidence::at("a.ts", 1, 1, 4, indented).id);
}

#[test]
fn diagnostic_centers_long_line_and_bounds_repeated_sites() {
    let line = format!("{}TARGET_CALL{}", "a".repeat(160_000), "b".repeat(60_000));
    let window = super::Evidence::diagnostic("gen.ts", 3, 3, 160_000, &line, 160_000);
    assert!(window.excerpt.contains("TARGET_CALL"));
    assert!(window.excerpt.chars().count() <= 400);
    let exact_id = super::Evidence::at("gen.ts", 3, 3, 160_000, &line).id;
    assert_eq!(window.id, exact_id);

    let mut total_bytes = 0usize;
    let mut ids = std::collections::HashSet::new();
    for i in 0..2_500usize {
        let col = i * 80;
        let row =
            super::Evidence::diagnostic("gen.ts", 3, 3, i64::try_from(col).unwrap(), &line, col);
        total_bytes += row.excerpt.len();
        ids.insert(row.id);
    }
    assert!(total_bytes <= 2_500 * 400);
    assert_eq!(ids.len(), 2_500);
}

#[test]
fn diagnostic_handles_multibyte_and_eol() {
    let line = format!("{}éTARGET{}", "x".repeat(500), "β".repeat(500));
    let target_byte = line.find("TARGET").unwrap();
    let inside = super::Evidence::diagnostic("a.ts", 1, 1, 0, &line, target_byte - 1);
    assert!(inside.excerpt.contains("TARGET"));
    assert!(inside.excerpt.chars().count() <= 400);
    let tail = super::Evidence::diagnostic("a.ts", 1, 1, 0, &line, line.len() + 50);
    assert!(tail.excerpt.ends_with('β'));
    assert!(tail.excerpt.chars().count() <= 400);
}
