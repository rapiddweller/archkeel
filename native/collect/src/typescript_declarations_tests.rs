// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: `typescript_declarations.rs`. The runs that need Node and the project compiler are
// ignored here and checked through the Python tests and the real scan.

use super::*;

#[test]
fn the_switch_is_one_exact_value() {
    assert_eq!(ALLOW_TYPESCRIPT, "ARCHKEEL_ALLOW_TYPESCRIPT");
}

#[test]
fn a_shape_links_only_a_definition_that_the_scan_holds() {
    let mut ids = HashMap::new();
    ids.insert(
        ("src/model.ts".to_owned(), 3, "Page".to_owned()),
        FactId::new("TSDEF-page"),
    );
    let held = json!({"shape": "named", "text": "Page", "binding": {
        "binding": "defined", "target": "src/model.ts#Page",
        "definition": {"file": "src/model.ts", "line": 3}}});
    let missing = json!({"shape": "named", "text": "Gone", "binding": {
        "binding": "defined", "target": "src/model.ts#Gone",
        "definition": {"file": "src/model.ts", "line": 9}}});
    assert_eq!(
        linked(&held, &ids)["binding"],
        json!({"binding": "defined", "target": "src/model.ts#Page", "definition_id": "TSDEF-page"})
    );
    assert_eq!(
        linked(&missing, &ids)["binding"],
        json!({"binding": "unproven", "cause": "missing_definition"})
    );
    assert!(serde_json::from_value::<TypeShape>(linked(&held, &ids)).is_ok());
}

#[test]
fn a_provider_document_without_a_toolchain_admits_no_symbol() {
    let document: Document = serde_json::from_value(json!({
        "provider": null,
        "gaps": [{"cause": "typescript_not_found", "reason": "no typescript"}],
    }))
    .unwrap();
    assert!(document.provider.is_none() && document.symbols.is_empty());
}
