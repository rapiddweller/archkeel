// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use serde_json::{Value, json};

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
fn evidence_at_preserves_exact_proof_excerpts_and_diagnostic_bounds_around_column() {
    use super::Evidence;

    // 1. Exact proof constructor `Evidence::at` never truncates single-line or multi-line witnesses.
    let spaces_450 = " ".repeat(450);
    let long_rust_call = format!("fn caller() {{ {spaces_450}target(); }}");
    let exact_call = Evidence::at("src/lib.rs", 1, 1, 464, &long_rust_call);
    assert_eq!(exact_call.excerpt, long_rust_call);
    assert_eq!(exact_call.excerpt.len(), long_rust_call.len());

    let long_rust_sig = format!("fn sig(x: {}) -> i32", "T".repeat(1200));
    let exact_sig = Evidence::at("src/lib.rs", 2, 2, 0, &long_rust_sig);
    assert_eq!(exact_sig.excerpt, long_rust_sig);

    let multiline = format!("fn sig(\n    x: {},\n) -> i32", "T".repeat(450));
    let sig = Evidence::at("src/lib.rs", 10, 12, 0, &multiline);
    assert_eq!(sig.excerpt.bytes().filter(|&b| b == b'\n').count(), 2);

    // 2. Normal short line with leading indentation stays intact on `Evidence::diagnostic`.
    let short = Evidence::diagnostic("src/a.ts", 4, 4, 4, "    const x = 1;");
    assert_eq!(short.excerpt, "    const x = 1;");
    assert_eq!((short.line, short.end_line, short.column), (4, 4, 4));
    assert_eq!(
        short.id,
        Evidence::at("src/a.ts", 4, 4, 4, "    const x = 1;").id
    );

    // 3. Empty / unavailable excerpt stays empty.
    let empty = Evidence::diagnostic("src/a.ts", 0, 0, 0, "");
    assert_eq!(empty.excerpt, "");

    // 4. Generated 220 KiB single line with access after column 150,000 keeps the target marker.
    let prefix = "a".repeat(160_000);
    let marker = "TARGET_ACCESS_AT_160K";
    let suffix = "b".repeat(60_000);
    let huge = format!("{prefix}{marker}{suffix}");
    assert!(huge.len() > 200 * 1024);
    let at_marker = i64::try_from(prefix.len()).unwrap();
    let hit = Evidence::diagnostic("src/gen.ts", 3, 3, at_marker, &huge);
    assert!(hit.excerpt.chars().count() <= 400);
    assert!(
        hit.excerpt.contains(marker),
        "excerpt missed marker: {}",
        hit.excerpt
    );
    assert_eq!((hit.line, hit.end_line, hit.column), (3, 3, at_marker));
    assert_eq!(
        hit.id,
        Evidence::at("src/gen.ts", 3, 3, at_marker, &huge).id
    );

    // 5. Multiple sites on one long line keep distinct IDs and columns; retained memory stays tiny.
    let sites: Vec<_> = (0..2_500)
        .map(|i| Evidence::diagnostic("src/gen.ts", 3, 3, i * 80, &huge))
        .collect();
    let distinct: std::collections::HashSet<_> = sites.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(distinct.len(), 2_500);
    let retained_bytes: usize = sites.iter().map(|e| e.excerpt.len()).sum();
    assert!(
        retained_bytes <= 2_500 * 400,
        "retained {retained_bytes} bytes"
    );

    // 6. Multibyte UTF-8 characters near the column boundary never panic or split code points.
    let utf8_line = format!("{}日本語テスト{}", "é".repeat(300), "🚀".repeat(300));
    let mid = i64::try_from("é".repeat(300).len() + 1).unwrap();
    let utf8 = Evidence::diagnostic("src/i18n.ts", 1, 1, mid, &utf8_line);
    assert!(utf8.excerpt.chars().count() <= 400);
    assert!(utf8.excerpt.contains("日本語テスト"));

    // 7. Access right at the end of a long line still returns up to 400 trailing characters.
    let end_col = i64::try_from(huge.len()).unwrap();
    let tail = Evidence::diagnostic("src/gen.ts", 3, 3, end_col, &huge);
    assert_eq!(tail.excerpt.chars().count(), 400);
    assert!(tail.excerpt.ends_with("bbbb"));
}
