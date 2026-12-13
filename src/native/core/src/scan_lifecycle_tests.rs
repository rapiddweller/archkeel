// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The S6 lifecycle check of declared types and constants in the native scan (#2617).

use super::*;

const STILL_PLANNED: &str = "hygiene:S6 lifecycle:.archkeel.json";
const BUILT: &str = "hygiene:lifecycle.planned_built:.archkeel.json/declarations:lib.Row";
const REFERENCED: &str = "hygiene:lifecycle.planned_referenced:.archkeel.json/declarations:lib.";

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

fn has(frame: &Value, id: &str) -> bool {
    assert!(
        frame["rules"]["SIG"].is_array(),
        "refused: {}",
        summary(frame)
    );
    frame.to_string().contains(id)
}

#[test]
fn a_planned_type_with_no_binding_or_an_absent_binding_is_consistent() {
    for (name, binding) in [("no-binding", None), ("absent", Some("app.lib.impl:Row"))] {
        let mut row = json!({"kind":"opaque","name":"Row","lifecycle":"planned"});
        if let Some(binding) = binding {
            row["binding"] = json!(binding);
        }
        let f = scan(name, json!({"types":[row]}), VALID);
        assert!(!has(&f, STILL_PLANNED), "{name}: {}", summary(&f));
        assert!(!has(&f, "hygiene:lifecycle."), "{name}: {}", summary(&f));
    }
}

#[test]
fn a_planned_type_or_constant_that_the_scan_observes_is_an_invalid_progression() {
    let row =
        json!({"kind":"opaque","name":"Row","lifecycle":"planned","binding":"app.lib.impl:Row"});
    let f = scan(
        "built-type",
        json!({"types":[row]}),
        "class Row:\n    pass\n",
    );
    assert!(has(&f, BUILT), "{}", summary(&f));
    assert!(!has(&f, STILL_PLANNED));

    let limit =
        json!({"name":"Row","binding":"app.lib.impl:Row","type":"integer","lifecycle":"planned"});
    let f = scan(
        "built-const",
        json!({"constants":[limit]}),
        "Row: int = 1\n",
    );
    assert!(has(&f, BUILT), "{}", summary(&f));
}

#[test]
fn a_built_declaration_that_names_a_planned_type_is_an_invalid_reference() {
    let types = json!([
        {"kind":"opaque","name":"Row","lifecycle":"planned"},
        {"kind":"record","name":"Page","binding":"app.lib.impl:Page","fields":[{"name":"rows","type":{"list":"Row"}}]}
    ]);
    let source = "class Page:\n    rows: list\n";
    let f = scan("reference", json!({"types":types}), source);
    assert!(has(&f, &format!("{REFERENCED}Page")), "{}", summary(&f));
    // The same record with a built element type has no such finding.
    let types = json!([
        {"kind":"opaque","name":"Row"},
        {"kind":"record","name":"Page","binding":"app.lib.impl:Page","fields":[{"name":"rows","type":{"list":"Row"}}]}
    ]);
    let f = scan("reference-ok", json!({"types":types}), source);
    assert!(
        !has(&f, "hygiene:lifecycle.planned_referenced"),
        "{}",
        summary(&f)
    );
}

#[test]
fn incomplete_binding_evidence_keeps_the_lifecycle_hold() {
    // The binding names a module that the scan does not read, so absence is not proven.
    let row = json!({"kind":"opaque","name":"Row","lifecycle":"planned","binding":"app.elsewhere.gone:Row"});
    let f = scan("unproven", json!({"types":[row]}), VALID);
    assert!(has(&f, STILL_PLANNED), "{}", summary(&f));
    assert!(!has(&f, "hygiene:lifecycle.planned_built"));
}
