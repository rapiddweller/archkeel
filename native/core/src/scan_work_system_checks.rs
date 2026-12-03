// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Assertions for system scan publication and preflight tests.

use super::{assert_refusal, empty_contract, mount, write_contract, COLLECTION_STARTS};
use serde_json::{json, Value};
use std::path::Path;

pub(super) fn publication(system: &Value, standalone: &Value, rule: &str, qualified: &str) {
    for key in ["rules", "rule_holds", "windows"] {
        assert_eq!(system[key][qualified], standalone[key][rule], "{key}");
    }
    assert_eq!(system["locations"], standalone["locations"]);
    for (gap, mut original) in system["collection_gaps"].as_array().unwrap().iter().zip(
        standalone["collection_gaps"]
            .as_array()
            .unwrap()
            .iter()
            .cloned(),
    ) {
        original["part"] = json!("service");
        assert_eq!(gap, &original);
    }
    assert_eq!(
        system["explain"]["budgets"],
        standalone["explain"]["budgets"]
    );
    assert_eq!(
        system["explain"]["rules"][qualified],
        standalone["explain"]["rules"][rule]
    );
    let files = &system["self_test"]["collect"]["contract_files"];
    assert_eq!(
        files["architecture-contract.json"],
        standalone["contract_digest"]
    );
    assert_eq!(files["system.json"], system["contract_digest"]);
    component_rows_keep_identity(system, standalone);
}

fn component_rows_keep_identity(system: &Value, standalone: &Value) {
    let components = system["topology"]["components"].as_array().unwrap();
    let original = standalone["topology"]["components"].as_array().unwrap();
    assert!(!original.is_empty());
    assert_eq!(components.len(), original.len());
    for (component, original) in components.iter().zip(original) {
        assert_eq!(component["id"], original["id"]);
        assert_eq!(component["part"], "service");
        assert_eq!(component["parent"], original["parent"]);
    }
}

pub(super) fn unavailable_and_mounted(
    root: &Path,
    request: &Value,
    second_config: &str,
    external: &str,
    invalid: &Value,
) {
    for (unavailable, expected) in [
        (
            second_config.replace("roots = [\"src-two\"]", "roots = [\"missing-src\"]"),
            "collect: unsupported: config: scan root is not a directory or file: missing-src",
        ),
        (
            second_config.replace("\"tsconfig-two.json\"", "\"missing-tsconfig.json\""),
            "collect: unsupported: config: scan TypeScript config is not a file: missing-tsconfig.json",
        ),
    ] {
        std::fs::write(root.join("two.toml"), unavailable).unwrap();
        assert_refusal(request, "contract", "rules[0].kind");
        write_contract(root, "two.json", &empty_contract());
        assert_eq!(assert_refusal(request, "config", expected), expected);
        write_contract(root, "two.json", invalid);
    }
    std::fs::write(root.join("two.toml"), second_config).unwrap();
    let mut mounted = empty_contract();
    mounted["components"] = json!([mount("inside.json")]);
    write_contract(root, "two.json", &mounted);
    assert_refusal(request, "contract", "inside.json");
    write_contract(root, "inside.json", invalid);
    assert_refusal(request, "contract", "inside.json");
    std::fs::write(root.join("two.toml"), external).unwrap();
    assert_refusal(request, "contract", "rules[0].kind");
    std::fs::write(root.join("two.toml"), second_config).unwrap();
    std::fs::rename(root.join("two.json"), root.join("unused.json")).unwrap();
    assert_refusal(request, "contract", "cannot read the contract two.json");
}

pub(super) fn complete_and_missing_config(root: &Path, request: &Value) {
    let before = COLLECTION_STARTS.get();
    let parses = archkeel_contract::parse_count();
    let capabilities = crate::scan_contracts::CAPABILITY_DECISIONS.get();
    let mut out = Vec::new();
    let (_, reason) =
        crate::write_response(crate::scan_answer, request.to_string().as_bytes(), &mut out);
    assert!(reason.is_none(), "{reason:?}");
    let frame: Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(
        frame["frame"]["system"]["parts"].as_array().unwrap().len(),
        2
    );
    assert_eq!(frame["frame"]["coverage"][0]["part"], "one");
    assert_eq!(frame["frame"]["coverage"][1]["part"], "two");
    assert_eq!(
        frame["frame"]["system"]["interfaces"][0]["provenance"],
        json!({
            "kind": "declared", "document": "system.json", "declaration_id": "one-to-two",
            "contract_digest": frame["frame"]["contract_digest"]
        })
    );
    assert_eq!(COLLECTION_STARTS.get(), before + 2);
    assert_eq!(archkeel_contract::parse_count(), parses + 2);
    assert_eq!(
        crate::scan_contracts::CAPABILITY_DECISIONS.get(),
        capabilities + 2
    );
    std::fs::rename(root.join("two.toml"), root.join("unused.toml")).unwrap();
    let frame = crate::scan_answer(request.to_string().as_bytes())
        .unwrap()
        .frame;
    assert_eq!(frame["outcome"], "refused");
    assert!(frame.get("status").is_none());
    assert_eq!(COLLECTION_STARTS.get(), before + 2);
}
