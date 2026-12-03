// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The optional Explorer records retain the collector identity and evidence.

use super::*;

#[test]
fn a_real_violation_resolves_to_the_same_import_observed_in_discovery() {
    use archkeel_facts::identity::{stable_id, Part};
    let root = fixture_repository("violation-reference", "Q-approved-window");
    fs::write(
        root.join("src/app/client/page.py"),
        "import app.service.secret\n",
    )
    .unwrap();
    let mut request = request(&root);
    request["topology"] = json!(true);
    let (verification, _) = frame(&request);
    request["mode"] = json!("discovery");
    let (discovery, _) = frame(&request);
    let rule = "CLIENT-NO-SECRET";
    let detail = &verification["details"][rule][0];
    let id = detail["fact_ids"][0].as_str().unwrap();
    assert_eq!(
        detail["id"],
        stable_id("VIO", &[Part::Text(rule), Part::Text(id)])
    );
    assert_eq!(detail["evidence_origin"], "observed");
    let source = &verification["coverage"][0]["source_observations"];
    let records = source["cited_records"].as_array().unwrap();
    let observed = records
        .iter()
        .flat_map(|section| section["records"].as_array().unwrap())
        .find(|row| row["id"] == id)
        .unwrap();
    assert_eq!(observed["evidence_ids"], detail["evidence"]);
    assert!(detail["evidence"].as_array().unwrap().iter().all(|id| {
        verification["locations"]
            .get(id.as_str().unwrap())
            .is_some()
    }));
    let discovery_imports = discovery["explorer"][0]["imports"].as_array().unwrap();
    let discovery_import = discovery_imports
        .iter()
        .find(|row| row["id"] == id)
        .unwrap();
    assert_eq!(discovery_import["evidence_ids"], detail["evidence"]);
    assert_eq!(
        source["files"],
        discovery["coverage"][0]["source_observations"]["files"]
    );
    let source_file = &discovery_import["source_file"];
    assert_eq!(source_file["kind"], "observed");
    assert!(source["files"]
        .as_array()
        .unwrap()
        .iter()
        .any(|file| file["id"] == source_file["id"]));
}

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
    let (mut expected, expected_gap) = frame(&request);
    assert!(expected.get("explorer").is_none());
    request["explorer"] = json!(true);
    let (mut detailed, actual_gap) = frame(&request);
    let parts = detailed
        .as_object_mut()
        .unwrap()
        .remove("explorer")
        .unwrap();
    // Explorer requests navigation, so only the navigation stream can change with that flag.
    for frame in [&mut detailed, &mut expected] {
        frame["coverage"][0]["states"]
            .as_object_mut()
            .unwrap()
            .remove("source_calls");
    }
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
