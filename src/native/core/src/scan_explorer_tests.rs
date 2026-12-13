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

fn code_index_frame(root: &Path) -> Value {
    let mut discovery = request(root);
    discovery["mode"] = json!("discovery");
    discovery["code_index"] = json!(true);
    let (observed, _) = frame(&discovery);
    assert_eq!(observed["outcome"], "completed", "{observed}");
    assert!(observed.get("status").is_none());
    observed
}

#[test]
fn code_index_reads_python_tests_outside_the_verification_roots() {
    let root = fixture_repository("code-index-python", "S-python-open-contract");
    fs::create_dir(root.join("tests")).unwrap();
    fs::write(
        root.join("src/app/subject.py"),
        "def changed():\n    return 1\n",
    )
    .unwrap();
    fs::write(
        root.join("tests/test_subject.py"),
        "from app.subject import changed\n\ndef helper():\n    return changed()\n\ndef test_direct():\n    return changed()\n\ndef test_indirect():\n    return helper()\n\ndef test_unrelated():\n    return 0\n",
    )
    .unwrap();
    let verification = request(&root);
    let (before, _) = frame(&verification);
    let observed = code_index_frame(&root);
    let (after, _) = frame(&verification);
    for field in ["status", "details", "gaps", "collection_gaps", "coverage"] {
        assert_eq!(before[field], after[field], "{field}");
    }
    let symbols = observed["explorer"][0]["symbols"].as_array().unwrap();
    let definition = |name| {
        symbols
            .iter()
            .find(|row| row["qualified_name"] == name)
            .expect("Python declaration")
    };
    let direct = definition("tests.test_subject.test_direct");
    let indirect = definition("tests.test_subject.test_indirect");
    let unrelated = definition("tests.test_subject.test_unrelated");
    let helper = definition("tests.test_subject.helper");
    let changed = definition("app.subject.changed");
    for test in [direct, indirect, unrelated] {
        assert_eq!(test["is_test"], true);
        let receipt = test["evidence_ids"][0].as_str().unwrap();
        assert_eq!(
            observed["locations"][receipt]["path"],
            "tests/test_subject.py"
        );
    }
    assert!(helper.get("is_test").is_none());
    let calls = observed["explorer"][0]["calls"].as_array().unwrap();
    for (from, to) in [(direct, changed), (indirect, helper), (helper, changed)] {
        assert!(
            calls.iter().any(|call| {
                call["source_definition_id"] == from["id"]
                    && call["target_definition_id"] == to["id"]
            }),
            "{from} -> {to}: {calls:?}"
        );
    }
    assert!(!calls
        .iter()
        .any(|call| call["source_definition_id"] == unrelated["id"]));
}

#[test]
fn code_index_reads_rust_cfg_test_and_cargo_test_targets() {
    let root = fixture_repository("code-index-rust", "P-rust-story");
    fs::create_dir(root.join("tests")).unwrap();
    fs::write(
        root.join("tests/integration.rs"),
        "#[test]\nfn integration_case() {}\n",
    )
    .unwrap();
    let source = root.join("src/lib.rs");
    let text = fs::read_to_string(&source).unwrap();
    fs::write(
        source,
        format!("{text}\npub fn changed() {{}}\n#[cfg(test)]\nmod local_tests {{\n    fn helper() {{ super::changed(); }}\n    #[test]\n    fn colocated() {{ helper(); }}\n    #[test]\n    fn direct() {{ super::changed(); }}\n    #[test]\n    fn unrelated() {{}}\n}}\n"),
    )
    .unwrap();
    let observed = code_index_frame(&root);
    let symbols = observed["explorer"][0]["symbols"].as_array().unwrap();
    for name in [".integration_case", ".local_tests.colocated"] {
        assert!(
            symbols.iter().any(|row| {
                row["is_test"] == true
                    && row["qualified_name"]
                        .as_str()
                        .is_some_and(|qualified| qualified.ends_with(name))
            }),
            "{name}: {observed}"
        );
    }
    let named = |suffix: &str| {
        symbols
            .iter()
            .find(|row| {
                row["qualified_name"]
                    .as_str()
                    .is_some_and(|name| name.ends_with(suffix))
            })
            .expect("Rust declaration")
    };
    let helper = named(".local_tests.helper");
    assert!(helper.get("is_test").is_none());
    let direct = named(".local_tests.direct");
    let indirect = named(".local_tests.colocated");
    let changed = named(".changed");
    let unrelated = named(".local_tests.unrelated");
    let calls = observed["explorer"][0]["calls"].as_array().unwrap();
    for (from, to) in [(direct, changed), (indirect, helper), (helper, changed)] {
        assert!(
            calls.iter().any(|call| {
                call["source_definition_id"] == from["id"]
                    && call["target_definition_id"] == to["id"]
            }),
            "{from} -> {to}: {calls:?}"
        );
    }
    assert!(!calls
        .iter()
        .any(|call| call["source_definition_id"] == unrelated["id"]));
}

#[test]
fn code_index_reads_colocated_typescript_tests_excluded_by_tsconfig() {
    let root = repository("code-index-typescript");
    fs::write(
        root.join("src/calculation.test.ts"),
        "import { test as check } from 'node:test';\nimport { changed as run } from './provider';\nfunction helper() { return run(); }\ncheck('keeps totals', () => helper());\n",
    )
    .unwrap();
    fs::write(
        root.join("src/unrelated.test.ts"),
        "function test(_title: string, callback: () => void) { callback(); }\ntest('not registered', () => {});\n",
    )
    .unwrap();
    fs::write(
        root.join("src/provider.ts"),
        "export function changed() { return 1; }",
    )
    .unwrap();
    let observed = code_index_frame(&root);
    let symbols = observed["explorer"][0]["symbols"].as_array().unwrap();
    let marked: Vec<_> = symbols
        .iter()
        .filter(|row| row["is_test"] == true)
        .collect();
    assert_eq!(marked.len(), 1, "{observed}");
    let evidence = marked[0]["evidence_ids"][0].as_str().unwrap();
    assert_eq!(
        observed["locations"][evidence]["path"],
        "src/calculation.test.ts"
    );
    assert_eq!(observed["locations"][evidence]["line"], 4);
    let named = |suffix: &str| {
        symbols
            .iter()
            .find(|row| {
                row["qualified_name"]
                    .as_str()
                    .is_some_and(|name| name.ends_with(suffix))
            })
            .unwrap()
    };
    let calls = observed["explorer"][0]["calls"].as_array().unwrap();
    for (from, to, through_import) in [
        (marked[0], named(".helper"), false),
        (named(".helper"), named(".changed"), true),
    ] {
        let edge = calls
            .iter()
            .find(|call| {
                call["source_definition_id"] == from["id"]
                    && call["target_definition_id"] == to["id"]
            })
            .expect("TypeScript call site");
        assert_eq!(edge["binding_import_id"].is_string(), through_import);
        let receipt = edge["evidence_ids"][0].as_str().unwrap();
        assert_eq!(
            observed["locations"][receipt]["path"],
            "src/calculation.test.ts"
        );
    }
}
