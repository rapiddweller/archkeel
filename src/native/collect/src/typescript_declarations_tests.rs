// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use crate::typescript_declarations_facts::{linked, Document};
use archkeel_facts::ids::FactId;
use archkeel_facts::type_shape::TypeShape;
use serde_json::json;
use std::collections::HashMap;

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

#[test]
fn no_analysis_without_the_compiler() {
    assert_ne!(
        std::env::var("ARCHKEEL_ALLOW_TYPESCRIPT").as_deref(),
        Ok("1")
    );
    let root = crate::tests::repository("H-typescript-checkout");
    let refusal = crate::tests::scan(&crate::tests::identity(root.to_str().unwrap()), 1 << 26)
        .err()
        .expect("import analysis must require the compiler");
    assert!(refusal.to_string().contains("not_allowed"), "{refusal}");
}
