// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The optional Explorer records retain the collector identity and evidence.

use super::*;

#[test]
#[ignore = "requires compiler facts; run with ARCHKEEL_ALLOW_BUILD=1"]
fn compiler_written_site_keeps_its_topology_edge_and_evidence() -> Result<(), String> {
    let root = fixture_repository("compiler-topology", "P-rust-story");
    // v6: a component is a directory with its own node, so the module files move into directories.
    for name in ["reservation", "stock"] {
        let directory = root.join("src").join(name);
        fs::create_dir(&directory).unwrap();
        fs::rename(
            root.join(format!("src/{name}.rs")),
            directory.join("mod.rs"),
        )
        .unwrap();
        let node = json!({
            "schema": "archkeel-contract-6", "id": name, "responsibilities": ["Own this directory."]
        });
        fs::write(directory.join(".archkeel.json"), node.to_string()).unwrap();
    }
    for args in [
        vec!["add", "-A"],
        vec![
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "-qm",
            "directories",
        ],
    ] {
        assert!(git_at(&root).args(args).status().unwrap().success());
    }

    let mut request = request(&root);
    request["topology"] = json!(true);
    let (frame, _) = frame(&request);
    let rule = "RESERVATION-NO-STOCK";
    assert_eq!(frame["rules"][rule][1], "FAIL", "{frame}");
    let finding = &frame["details"][rule][0];
    let site = &finding["fact_ids"][0];
    let evidence = &finding["evidence"][0];
    assert!(site.as_str().unwrap().starts_with("SITE-"));
    let topology = &frame["topology"];
    assert_eq!(topology["complete"], true);
    assert_eq!(topology["truncated"], false);
    for (level, source, target) in [
        ("edges", &finding["source"], &finding["target"]),
        (
            "component_edges",
            &finding["source_component"],
            &finding["target_component"],
        ),
    ] {
        let edge = topology[level]
            .as_array()
            .unwrap()
            .iter()
            .find(|edge| edge["source"] == *source && edge["target"] == *target)
            .ok_or_else(|| format!("missing {level} for {site}: {topology}"))?;
        assert_eq!(edge["resolution"], "resolved");
        assert!(edge["facts"]
            .as_array()
            .unwrap()
            .contains(&json!({"id": site})));
        assert!(edge["evidence"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["evidence_id"] == *evidence));
        assert!(edge["rules"].as_array().unwrap().contains(&json!(rule)));
    }
    Ok(())
}

#[test]
fn published_windows_keep_the_model_assignment_and_rejected_approval() {
    let root = fixture_repository("publication-window", "Q-approved-window");
    let request = request(&root);
    let (approved, _) = frame(&request);
    let inventory = &approved["windows"]["WINDOWS-ACCEPTED"][0];
    assert_eq!(approved["rules"]["WINDOWS-ACCEPTED"][1], "FAIL");
    assert_eq!(inventory["component"]["kind"], "assigned");
    assert_eq!(inventory["component"]["component_id"], "service");
    assert!(inventory.get("approval").is_none());
    assert_eq!(
        inventory["rejected_approvals"][0],
        json!({"approval_id": "REVIEW-WRITER", "reason": "human_authorization_missing"})
    );
    let origin = &inventory["origin"];
    assert_eq!(origin["kind"], "gap");
    assert!(approved["collection_gaps"]
        .as_array()
        .unwrap()
        .iter()
        .any(|gap| gap["id"] == origin["id"]));

    assert_window_evidence(&approved["verification"], origin, inventory);
    let path = root.join(".archkeel.json");
    let mut contract: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    contract["declarations"]["window_patterns"][0]["entry_digest"] = json!("0".repeat(64));
    fs::write(&path, contract.to_string()).unwrap();
    let (rejected, _) = frame(&request);
    let inventory = &rejected["windows"]["WINDOWS-ACCEPTED"][0];
    let finding = &rejected["details"]["WINDOWS-ACCEPTED"][0];
    assert_eq!(rejected["rules"]["WINDOWS-ACCEPTED"][1], "FAIL");
    assert_eq!(finding["window_id"], inventory["id"]);
    assert_eq!(finding["source_component"], "service");
    assert_eq!(
        finding["source_component"],
        inventory["component"]["component_id"]
    );
    assert!(finding["target_component"].is_null());
    assert!(inventory.get("approval").is_none());
    assert_eq!(
        inventory["rejected_approvals"][0],
        json!({"approval_id": "REVIEW-WRITER", "reason": "digest_changed"})
    );
}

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
    for (frame, state) in [
        (&mut detailed, "unsupported"),
        (&mut expected, "not_requested"),
    ] {
        for pointer in ["/coverage/0/states", "/verification/coverage/0/states"] {
            let states = frame.pointer_mut(pointer).unwrap().as_object_mut().unwrap();
            assert_eq!(
                states.remove("source_calls"),
                Some(json!(state)),
                "{pointer}"
            );
        }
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
    // TypeScript emits structural symbols alongside imports and files.
    let symbols = part["symbols"].as_array().unwrap();
    assert!(!symbols.is_empty());
    assert!(
        symbols.iter().any(|row| {
            row["qualified_name"]
                .as_str()
                .is_some_and(|name| name.contains("Invoice"))
        }),
        "{symbols:?}"
    );
    assert!(!part["files"].as_array().unwrap().is_empty());
}

#[test]
#[ignore = "requires compiler facts; run with ARCHKEEL_ALLOW_BUILD=1"]
fn an_observed_rust_failure_does_not_publish_a_pass_premise() {
    let root = fixture_repository("compiler-premise", "P-rust-story");
    let (frame, _) = frame(&request(&root));
    let rule = "RESERVATION-NO-STOCK";
    assert_eq!(frame["rules"][rule][1], "FAIL", "{frame}");
    let finding = &frame["details"][rule][0];
    assert_eq!(finding["id"], "VIO-ec309fc5dc2fed4b");
    assert_eq!(finding["fact_ids"], json!(["SITE-12b092a0fa92d7ce"]));
    assert_eq!(finding["evidence"], json!(["EVD-16509ae02c1b203b"]));
    assert_eq!(finding["evidence_origin"], "observed");
    assert!(frame["premises"].get(rule).is_none());
}

/// A single scan names no part: the frame of one part carries no `part` key in any row (the rows of a system run do).
#[test]
fn a_single_part_frame_has_no_part_key() {
    let root = fixture_repository("single-part-untagged", "Q-approved-window");
    let mut request = request(&root);
    request["explorer"] = json!(true);
    request["topology"] = json!(true);
    let (frame, _) = frame(&request);
    assert_eq!(frame["outcome"], "completed");
    assert!(!frame["explorer"].as_array().unwrap().is_empty());
    assert!(!frame["coverage"].as_array().unwrap().is_empty());
    // The coverage row keeps its old `"part": null`; no row names a part.
    let text = frame.to_string();
    assert!(
        !text.contains("\"part\":\""),
        "a single part is tagged: {text}"
    );
    assert_eq!(frame["coverage"][0]["part"], Value::Null);
}

fn assert_window_evidence(verification: &Value, origin: &Value, inventory: &Value) {
    let gap = verification["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|gap| gap["id"] == origin["id"])
        .unwrap();
    assert!(gap["affected_rules"]
        .as_array()
        .unwrap()
        .contains(&json!("WINDOWS-ACCEPTED")));
    assert_eq!(gap["evidence"], inventory["evidence"]);
    assert!(verification["shared_window_gap_ids"].as_u64().unwrap() > 0);
    assert_eq!(
        verification["gaps_count"],
        verification["gaps"].as_array().unwrap().len()
    );
}
