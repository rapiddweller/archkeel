// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: `typescript_declarations.rs`. The runs that need Node and the project compiler are
// ignored here and checked through the Python tests and the real scan.

use super::*;
use crate::typescript_declarations_facts::{linked, Document};
use archkeel_facts::ids::FactId;
use archkeel_facts::type_shape::TypeShape;
use serde_json::json;
use std::collections::HashMap;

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

#[test]
fn a_scan_that_asks_without_the_switch_states_the_cause_and_no_symbol() {
    assert!(!allowed(), "run this test without {ALLOW_TYPESCRIPT}");
    let root = crate::tests::repository("H-typescript-checkout");
    let mut config = std::fs::read_to_string(root.join("archkeel.toml")).unwrap();
    config.push_str("typescript_declarations = true\n");
    std::fs::write(root.join("archkeel.toml"), config).unwrap();
    crate::tests::commit(&root);
    let text = root.to_str().unwrap();
    let scanned = crate::tests::scan(&crate::tests::identity(text), 1 << 26).unwrap();
    let facts = &scanned.reply.reply().facts;
    assert!(!facts
        .sections
        .iter()
        .any(|section| matches!(section, Section::Symbols(_))));
    assert!(facts.coverage.gaps.iter().any(|gap| {
        matches!(
            &gap.data,
            GapFact::CollectionGap(data)
                if matches!(data.effect, Some(archkeel_facts::data::GapEffect::Symbols { .. }))
        )
    }));
    let premise = facts.scope_premise.clone().unwrap_or_default();
    assert!(
        premise.contains(&format!(
            "TypeScript declarations are not provided: {NOT_ALLOWED}"
        )),
        "{premise}"
    );
}
