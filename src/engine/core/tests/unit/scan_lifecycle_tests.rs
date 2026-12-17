// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The S6 lifecycle check of declared types and constants in the native scan (#2617).

use super::*;

const STILL_PLANNED: &str = "hygiene:S6 lifecycle:.archkeel.json";
const BUILT: &str = "hygiene:lifecycle.planned_built:.archkeel.json/declarations:lib.Row";

fn referenced(item: &str, planned: &str) -> String {
    format!("hygiene:lifecycle.planned_referenced:.archkeel.json/declarations:lib.{item}: lib.{planned}")
}

fn scan(name: &str, lib_extra: Value, source: &str) -> Value {
    let mut lib = node("lib");
    lib["provides"] =
        json!([{"id":"api","operations":[{"name":"decide","binding":"app.lib.impl:decide"}]}]);
    for field in ["types", "constants"] {
        if !lib_extra[field].is_null() {
            lib[field] = lib_extra[field].clone();
        }
    }
    let rules = json!([rule("SIG", "signature_conformity", "docs/architecture.md")]);
    let root = python_repo(name, rules, lib, "");
    fs::write(root.join("src/app/lib/impl.py"), source).unwrap();
    frame(&request(&root)).0
}

/// The ids of the unsupported hygiene rows of a frame, after a check that the scan was not refused.
fn rows(frame: &Value) -> Vec<String> {
    assert!(
        frame["rules"]["SIG"].is_array(),
        "refused: {}",
        summary(frame)
    );
    frame["unsupported"]["rules"]
        .as_object()
        .map(|rows| rows.keys().cloned().collect())
        .unwrap_or_default()
}

fn has(frame: &Value, id: &str) -> bool {
    rows(frame).iter().any(|row| row == id)
}

fn lifecycle_rows(frame: &Value) -> Vec<String> {
    rows(frame)
        .into_iter()
        .filter(|row| row.starts_with("hygiene:lifecycle.") || row.starts_with(STILL_PLANNED))
        .collect()
}

fn opaque(name: &str) -> Value {
    json!({"kind":"opaque","name":name,"lifecycle":"planned"})
}

fn page(field_type: Value) -> Value {
    json!({"kind":"record","name":"Page","binding":"app.lib.impl:Page","fields":[{"name":"rows","type":field_type}]})
}

const PAGE_SOURCE: &str = "class Page:\n    rows: list\n";

#[test]
fn an_unreferenced_planned_type_stays_a_coverage_gap() {
    for (name, binding) in [("no-binding", None), ("absent", Some("app.lib.impl:Row"))] {
        let mut row = opaque("Row");
        if let Some(binding) = binding {
            row["binding"] = json!(binding);
        }
        let f = scan(name, json!({"types":[row]}), VALID);
        assert!(has(&f, STILL_PLANNED), "{name}: {:?}", rows(&f));
    }
}

#[test]
fn a_referenced_planned_type_with_no_or_absent_binding_is_decided() {
    for (name, binding) in [
        ("ref-no-binding", None),
        ("ref-absent", Some("app.lib.impl:Row")),
    ] {
        let mut row = opaque("Row");
        if let Some(binding) = binding {
            row["binding"] = json!(binding);
        }
        let planned_user = json!({"kind":"record","name":"Plan","lifecycle":"planned","fields":[{"name":"rows","type":"Row"}]});
        let f = scan(name, json!({"types":[row, planned_user]}), VALID);
        // `Plan` is planned and unreferenced: only its own hold remains.
        assert!(
            lifecycle_rows(&f) == [STILL_PLANNED],
            "{name}: {:?}",
            rows(&f)
        );
    }
}

#[test]
fn a_planned_type_or_constant_that_the_scan_observes_is_an_invalid_progression() {
    let mut row = opaque("Row");
    row["binding"] = json!("app.lib.impl:Row");
    let f = scan(
        "built-type",
        json!({"types":[row]}),
        "class Row:\n    pass\n",
    );
    assert_eq!(lifecycle_rows(&f), [BUILT], "{:?}", rows(&f));

    let limit =
        json!({"name":"Row","binding":"app.lib.impl:Row","type":"integer","lifecycle":"planned"});
    let f = scan(
        "built-const",
        json!({"constants":[limit]}),
        "Row: int = 1\n",
    );
    assert_eq!(lifecycle_rows(&f), [BUILT], "{:?}", rows(&f));
}

#[test]
fn a_built_declaration_that_names_a_planned_type_is_an_invalid_reference() {
    let types = json!([opaque("Row"), page(json!({"list":"Row"}))]);
    let f = scan("reference", json!({"types":types}), PAGE_SOURCE);
    assert!(has(&f, &referenced("Page", "Row")), "{:?}", rows(&f));
    // The same record with a built element type has no such finding.
    let types = json!([{"kind":"opaque","name":"Row"}, page(json!({"list":"Row"}))]);
    let f = scan("reference-ok", json!({"types":types}), PAGE_SOURCE);
    assert!(lifecycle_rows(&f).is_empty(), "{:?}", rows(&f));
}

#[test]
fn one_declaration_that_names_two_planned_types_reports_both() {
    let types = json!([
        opaque("Key"),
        opaque("Row"),
        page(json!({"map":["Key","Row"]}))
    ]);
    let f = scan("two", json!({"types":types}), PAGE_SOURCE);
    for planned in ["Key", "Row"] {
        assert!(
            has(&f, &referenced("Page", planned)),
            "{planned}: {:?}",
            rows(&f)
        );
    }
    // Both planned types are named, so neither stays a coverage gap.
    assert!(!has(&f, STILL_PLANNED), "{:?}", rows(&f));
}

#[test]
fn an_error_type_that_is_planned_is_an_invalid_reference() {
    let mut lib = node("lib");
    lib["types"] = json!([opaque("Row")]);
    lib["provides"] = json!([{"id":"api","operations":[
        {"name":"decide","binding":"app.lib.impl:decide","errors":["Row"],
         "signature":{"parameters":[],"returns":"bool"}}]}]);
    let rules = json!([rule("SIG", "signature_conformity", "docs/architecture.md")]);
    let root = python_repo("errors", rules, lib, "");
    fs::write(
        root.join("src/app/lib/impl.py"),
        "def decide() -> bool:\n    return True\n",
    )
    .unwrap();
    let f = frame(&request(&root)).0;
    assert!(has(&f, &referenced("api.decide", "Row")), "{:?}", rows(&f));
}

#[test]
fn incomplete_binding_evidence_keeps_the_lifecycle_hold() {
    // The binding names a module that the scan does not read, so absence is not proven.
    let mut row = opaque("Row");
    row["binding"] = json!("app.elsewhere.gone:Row");
    let user = json!({"kind":"record","name":"Page","binding":"app.lib.impl:Page","fields":[{"name":"rows","type":"Row"}]});
    let f = scan("unproven", json!({"types":[row, user]}), PAGE_SOURCE);
    assert!(has(&f, STILL_PLANNED), "{:?}", rows(&f));
    assert!(!has(&f, BUILT));
}
