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
    let file = FileFact::of(("src/a.py", "app.a"), false, "E-1".to_owned());
    let value = serde_json::to_value(file).unwrap();
    assert!(value.get("class_inventory_empty").is_none());
    let read: FileFact = serde_json::from_value(value).unwrap();
    assert_eq!(read.class_inventory_empty, None);
}

fn reply() -> Value {
    json!({
        "protocol_version": "11.0.0",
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
    let saved = super::SavedReply::new(&decoded);
    let saved: Value = serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap();
    assert_eq!(saved["protocol_version"], "14.0.0");
    assert_eq!(saved["facts"]["source"], reply()["facts"]["source"]);
    assert_eq!(saved["facts"]["coverage"], reply()["facts"]["coverage"]);
    assert!(saved["facts"].get("written_sites").is_none());
    assert!(saved["facts"].get("scope_premise").is_none());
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
