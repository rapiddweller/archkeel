// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The optional Explorer records retain the collector identity and evidence.

use super::*;

#[test]
fn explorer_projects_the_same_scan_without_changing_its_ruling() {
    let root = repository("explorer-facts");
    import_only(&root);
    // The config states the test scope: the Explorer default (AD-1119) then leaves the scan as it is.
    let config = root.join("archkeel.toml");
    let text = fs::read_to_string(&config).unwrap();
    fs::write(&config, format!("{text}exclude_test_sources = false\n")).unwrap();
    fs::write(
        root.join("src/invoice.ts"),
        "export class Invoice { amount: number = 3; static total(): number { return 3; } }",
    )
    .unwrap();
    let mut request = request(&root);
    let (expected, expected_gap) = frame(&request);
    assert!(expected.get("explorer").is_none());
    request["explorer"] = json!(true);
    let (mut detailed, actual_gap) = frame(&request);
    let parts = detailed
        .as_object_mut()
        .unwrap()
        .remove("explorer")
        .unwrap();
    assert_eq!((detailed.clone(), actual_gap), (expected, expected_gap));
    let part = &parts[0];
    assert_eq!(part["language"], "typescript");
    assert!(part["part"].is_null());
    let imports = part["imports"].as_array().unwrap();
    assert!(imports.iter().any(|row| row["resolution"] == "local"));
    for row in imports {
        for id in row["evidence_ids"].as_array().unwrap() {
            assert!(detailed["locations"][id.as_str().unwrap()]["path"].is_string());
        }
    }
    // TypeScript is import level in 5.0: the part states imports and files, and no symbols.
    assert!(part["symbols"].as_array().is_none_or(Vec::is_empty));
    assert!(!part["files"].as_array().unwrap().is_empty());
}
