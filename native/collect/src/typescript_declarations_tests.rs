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

fn symbol_ids(reply: &Reply) -> Vec<String> {
    reply
        .facts
        .sections
        .iter()
        .filter_map(|section| match section {
            Section::Symbols(rows) => Some(rows.iter().map(|row| row.id.as_str().to_owned())),
            _ => None,
        })
        .flatten()
        .collect()
}

#[test]
fn a_scan_that_asks_without_the_switch_states_the_cause_and_no_symbol() {
    assert!(!allowed(), "run this test without {ALLOW_TYPESCRIPT}");
    let root = crate::tests::repository("H-typescript-checkout");
    let baseline =
        crate::tests::scan(&crate::tests::identity(root.to_str().unwrap()), 1 << 26).unwrap();
    let baseline_ids = symbol_ids(baseline.reply.reply());
    let mut config = std::fs::read_to_string(root.join("archkeel.toml")).unwrap();
    config.push_str("typescript_declarations = true\n");
    std::fs::write(root.join("archkeel.toml"), config).unwrap();
    crate::tests::commit(&root);
    let text = root.to_str().unwrap();
    let scanned = crate::tests::scan(&crate::tests::identity(text), 1 << 26).unwrap();
    let facts = &scanned.reply.reply().facts;
    assert_eq!(symbol_ids(scanned.reply.reply()), baseline_ids);
    // A coverage gap is a window: the provider cause never becomes one (AD-3420).
    assert!(facts.coverage.gaps.is_empty(), "{:?}", facts.coverage.gaps);
    let premise = facts.scope_premise.clone().unwrap_or_default();
    assert!(
        premise.contains(&format!(
            "TypeScript declarations are not provided: {NOT_ALLOWED}"
        )),
        "{premise}"
    );
}

/// A byte that changed after the provider measured it is refused, and nothing of the run is admitted.
#[test]
fn a_changed_byte_in_a_measured_file_is_refused_as_a_moved_input() {
    let root = crate::tests::repository("H-typescript-checkout");
    let file = "src/domain/order.ts";
    let measured = sha256_hex(&std::fs::read(root.join(file)).unwrap());
    let document = |sha: &str| -> Document {
        serde_json::from_value(json!({
            "provider": {"typescript": "5.9.3", "node": "v26", "script_sha256": "0".repeat(64),
                "tsconfig_sha256": "0".repeat(64), "diagnostics": null},
            "inputs": [{"path": file, "sha256": sha}],
        }))
        .unwrap()
    };
    assert!(moved_inputs(&root, &document(&measured)).is_empty());
    std::fs::write(root.join(file), "export const changed = 1;\n").unwrap();
    assert_eq!(moved_inputs(&root, &document(&measured)), [file]);

    crate::tests::commit(&root);
    let text = root.to_str().unwrap();
    let scanned = crate::tests::scan(&crate::tests::identity(text), 1 << 26).unwrap();
    let before_ids: Vec<String> = scanned
        .reply
        .reply()
        .facts
        .sections
        .iter()
        .filter_map(|section| match section {
            Section::Symbols(rows) => Some(rows.iter().map(|row| row.id.as_str().to_owned())),
            _ => None,
        })
        .flatten()
        .collect();
    let mut reply = scanned.reply.reply().clone();
    admit(&mut reply, &root, document(&measured));
    let after_ids: Vec<String> = reply
        .facts
        .sections
        .iter()
        .filter_map(|section| match section {
            Section::Symbols(rows) => Some(rows.iter().map(|row| row.id.as_str().to_owned())),
            _ => None,
        })
        .flatten()
        .collect();
    assert_eq!(after_ids, before_ids);
    let premise = reply.facts.scope_premise.unwrap_or_default();
    assert!(premise.contains("input_changed"), "{premise}");
}
