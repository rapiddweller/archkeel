// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! A refused verification carries a reason without a verdict.

use std::path::Path;

use serde_json::{json, Value};

use super::tests::{fixture_repository, repository, request};
use super::COLLECTION_STARTS;

pub(super) fn assert_refusal(request: &Value, subject: &str, expected: &str) -> String {
    let before = COLLECTION_STARTS.get();
    let mut out = Vec::new();
    let (code, reason) =
        crate::write_response(crate::scan_answer, request.to_string().as_bytes(), &mut out);
    assert_eq!(code, 3, "{expected}: {reason:?}");
    assert!(reason.is_none(), "{reason:?}");
    let response: Value = serde_json::from_slice(&out).unwrap();
    let frame = &response["frame"];
    assert_eq!(frame["mode"], "verification");
    assert_eq!(frame["outcome"], "refused");
    assert!(frame.get("status").is_none());
    assert!(frame.get("rules").is_none());
    let reason = frame["reason"].as_str().unwrap();
    assert!(
        reason.contains(subject) && reason.contains(expected),
        "{reason}"
    );
    assert_eq!(COLLECTION_STARTS.get(), before, "{reason}");
    reason.to_owned()
}

pub(super) fn write_contract(root: &Path, path: &str, body: &Value) {
    std::fs::write(root.join(path), body.to_string()).unwrap();
}
#[test]
fn discovery_without_a_contract_retains_observations_and_cannot_satisfy_verification() {
    let root = repository("discovery-without-contract");
    let before = COLLECTION_STARTS.get();
    let request = request(&root);
    std::fs::rename(
        root.join("architecture-contract.json"),
        root.join("unused.json"),
    )
    .unwrap();
    assert_refusal(&request, "contract", "cannot read the contract");

    let mut discovery = request;
    discovery["mode"] = json!("discovery");
    discovery["explorer"] = json!(true);
    let parses = archkeel_contract::parse_count();
    let rules = archkeel_eval::rule_execution_count();
    let answer = crate::scan_answer(discovery.to_string().as_bytes()).unwrap();
    let frame = Value::Object(answer.frame);
    assert_eq!(frame["mode"], "discovery");
    assert_eq!(frame["outcome"], "completed");
    assert!(frame.get("status").is_none());
    assert!(frame.get("rules").is_none());
    assert!(frame.get("contract_digest").is_none());
    assert!(frame["explorer"][0]["files"]
        .as_array()
        .is_some_and(|files| !files.is_empty()));
    let coverage = &frame["coverage"][0];
    assert_eq!(
        coverage["source_observations"]["files"],
        frame["explorer"][0]["files"]
    );
    assert_eq!(coverage["states"]["source_calls"], "unsupported");
    assert_eq!(coverage["linked"], true);
    assert!(coverage["source_digest"].is_string());
    assert!(coverage["inputs"]
        .as_array()
        .is_some_and(|inputs| !inputs.is_empty()));
    assert_eq!(COLLECTION_STARTS.get(), before + 1);
    assert_eq!(archkeel_contract::parse_count(), parses);
    assert_eq!(archkeel_eval::rule_execution_count(), rules);
}

pub(super) fn empty_contract() -> Value {
    json!({"schema_version": "3.26.0", "components": [], "rules": []})
}
#[test]
fn overlapping_system_components_stop_verification_with_or_without_a_view() {
    let root = fixture_repository("system-overlap", "Q-approved-window");
    let part = |id| {
        json!({
            "id": id, "title": id, "config": "archkeel.toml",
            "responsibilities": ["Check the service."],
            "forbidden_responsibilities": ["Check another part."],
            "provides": ["The service."],
        })
    };
    write_contract(
        &root,
        "system.json",
        &json!({
            "schema_version": "archkeel-system-contract-1", "kind": "system", "title": "Overlap",
            "parts": [part("one"), part("two")], "interfaces": [], "rules": [],
        }),
    );
    let mut request = request(&root);
    request["config"] = json!("system.json");
    for (topology, html) in [(false, false), (true, false), (false, true), (true, true)] {
        request["topology"] = json!(topology);
        request["html"] = json!(html);
        let answer = crate::scan_answer(request.to_string().as_bytes()).unwrap();
        let frame = answer.frame;
        assert_eq!(frame["outcome"], "failed");
        assert!(frame["reason"]
            .as_str()
            .unwrap()
            .starts_with("system: two parts name the component "));
        assert!(!frame.contains_key("status"));
    }
}
#[test]
fn system_publication_preserves_window_evidence_and_contract_provenance() {
    let root = fixture_repository("system-publication", "Q-approved-window");
    let document = json!({
        "schema_version": "archkeel-system-contract-1", "kind": "system", "title": "Fixture",
        "parts": [{
            "id": "service", "title": "Service", "config": "archkeel.toml",
            "responsibilities": ["Check the service."],
            "forbidden_responsibilities": ["Check another part."],
            "provides": ["The service."],
        }],
        "interfaces": [], "rules": [],
    });
    write_contract(&root, "system.json", &document);
    let mut request = request(&root);
    request["topology"] = json!(true);
    request["explorer"] = json!(true);
    let standalone = Value::Object(
        crate::scan_answer(request.to_string().as_bytes())
            .unwrap()
            .frame,
    );
    request["config"] = json!("system.json");
    request["html"] = json!(true);
    let answer = crate::scan_answer(request.to_string().as_bytes()).unwrap();
    assert!(answer.html.is_some());
    let system = Value::Object(answer.frame);
    assert_eq!(system["outcome"], "completed", "{}", system["reason"]);
    assert_eq!(system["status"], "FAIL");
    assert_eq!(system["system"]["parts"][0]["status"], system["status"]);
    assert_eq!(system["system"]["parts"][0]["profile"], "python");
    assert_eq!(system["coverage"][0]["part"], "service");
    let assignment = &system["windows"]["WINDOWS-ACCEPTED/service"][0]["component"];
    let files = system["coverage"][0]["source_observations"]["files"]
        .as_array()
        .unwrap();
    assert!(files
        .iter()
        .any(|file| file["id"] == assignment["module_fact_id"]
            && file["evidence_id"] == assignment["evidence"]));
    assert_eq!(system["explorer"][0]["part"], "service");
    let rule = "WINDOWS-ACCEPTED";
    let qualified = "WINDOWS-ACCEPTED/service";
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
    let components = system["topology"]["components"].as_array().unwrap();
    let original = standalone["topology"]["components"].as_array().unwrap();
    assert!(!original.is_empty());
    assert_eq!(components.len(), original.len());
    for (component, original) in components.iter().zip(original) {
        assert_eq!(component["id"], original["id"]);
        assert_eq!(component["part"], "service");
        assert_eq!(component["parent"], original["parent"]);
    }
    request["topology"] = json!(false);
    request["html"] = json!(false);
    let bare = crate::scan_answer(request.to_string().as_bytes()).unwrap();
    assert!(!bare.frame.contains_key("topology"));
    assert_eq!(bare.frame.get("explain"), system.get("explain"));
}
pub(super) fn mount(path: &str) -> Value {
    json!({
        "id": "C-A", "label": "a", "packages": ["shop.a"],
        "responsibilities": ["Own a."], "forbidden_responsibilities": [],
        "provenance": ["README.md"], "inside": path
    })
}
#[test]
fn a_system_refuses_an_invalid_later_contract_before_any_collection() {
    let root = repository("system-preflight");
    let part = |name| {
        json!({
            "id": name, "title": name, "config": format!("{name}.toml"),
            "responsibilities": ["Check this part."],
            "forbidden_responsibilities": ["Check another part."],
            "provides": ["The result of this part."]
        })
    };
    write_contract(
        &root,
        "system.json",
        &json!({
            "schema_version": "archkeel-system-contract-1", "kind": "system", "title": "Fixture",
            "parts": [part("one"), part("two")],
            "interfaces": [{
                "id": "one-to-two", "source": "one", "target": "two",
                "title": "Collector request", "schema": "tsconfig.json"
            }],
            "rules": []
        }),
    );
    let config = std::fs::read_to_string(root.join("archkeel.toml")).unwrap();
    for name in ["one", "two"] {
        std::fs::write(
            root.join(format!("{name}.toml")),
            config.replace("architecture-contract.json", &format!("{name}.json")),
        )
        .unwrap();
    }
    write_contract(&root, "one.json", &empty_contract());
    let mut request = request(&root);
    request["config"] = json!("system.json");

    let mut invalid = empty_contract();
    invalid["rules"] = json!([{"kind": "unknown_rule"}]);
    write_contract(&root, "two.json", &invalid);
    let contract_reason = assert_refusal(&request, "contract", "rules[0].kind");
    let first_config = config.replace("architecture-contract.json", "one.json");
    std::fs::write(
        root.join("one.toml"),
        first_config.replace("\"src\"", "\"missing-src\""),
    )
    .unwrap();
    assert_eq!(
        assert_refusal(&request, "contract", "rules[0].kind"),
        contract_reason
    );
    std::fs::write(root.join("one.toml"), first_config).unwrap();
    std::fs::create_dir(root.join("src-two")).unwrap();
    std::fs::write(root.join("src-two/second.ts"), "export const second = 2;").unwrap();
    std::fs::write(root.join("tsconfig-two.json"), r#"{"include":["src-two"]}"#).unwrap();
    let second_config = config
        .replace("architecture-contract.json", "two.json")
        .replace("\"src\"", "\"src-two\"")
        .replace("tsconfig.json", "tsconfig-two.json");
    let external = format!("{second_config}\ncollector_argv = [\"/unused\"]\n");
    std::fs::write(root.join("two.toml"), &external).unwrap();
    assert_refusal(&request, "contract", "rules[0].kind");
    write_contract(&root, "two.json", &empty_contract());
    assert_refusal(
        &request,
        "collector",
        "the run uses the configured collector",
    );
    std::fs::write(
        root.join("two.toml"),
        format!("{second_config}\nroots_typo = []\n"),
    )
    .unwrap();
    assert_refusal(&request, "config", "[scan] requires");
    write_contract(&root, "two.json", &invalid);
    assert_refusal(&request, "contract", "rules[0].kind");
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
        assert_refusal(&request, "contract", "rules[0].kind");
        write_contract(&root, "two.json", &empty_contract());
        assert_eq!(assert_refusal(&request, "config", expected), expected);
        write_contract(&root, "two.json", &invalid);
    }
    std::fs::write(root.join("two.toml"), &second_config).unwrap();
    let mut mounted = empty_contract();
    mounted["components"] = json!([mount("inside.json")]);
    write_contract(&root, "two.json", &mounted);
    assert_refusal(&request, "contract", "inside.json");
    write_contract(&root, "inside.json", &invalid);
    assert_refusal(&request, "contract", "inside.json");
    std::fs::write(root.join("two.toml"), external).unwrap();
    assert_refusal(&request, "contract", "rules[0].kind");
    std::fs::write(root.join("two.toml"), second_config).unwrap();
    std::fs::rename(root.join("two.json"), root.join("unused.json")).unwrap();
    assert_refusal(&request, "contract", "cannot read the contract two.json");
    let mut unsupported = empty_contract();
    unsupported["rules"] = json!([{
        "id": "SYMBOL", "kind": "forbidden_dependency", "source": "shop.a", "target": "shop.b",
        "target_symbol": "item", "include_type_checking": true,
        "rationale": "Keep the boundary.", "provenance": ["README.md"], "decided_by": "architect"
    }]);
    write_contract(&root, "two.json", &unsupported);
    assert_refusal(&request, "contract", "SYMBOL");
    write_contract(&root, "two.json", &empty_contract());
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
#[test]
fn invalid_contracts_do_not_start_a_collector() {
    let root = repository("invalid-before-collector");
    for (field, value, expected) in [
        (
            "rules",
            serde_json::json!([{"kind": "unknown_rule"}]),
            "rules[0].kind",
        ),
        ("components", json!([mount("missing.json")]), "missing.json"),
    ] {
        let mut contract = empty_contract();
        contract[field] = value;
        write_contract(&root, "architecture-contract.json", &contract);
        assert_refusal(&request(&root), "contract", expected);
    }
}
#[test]
fn a_parse_work_refusal_has_no_verdict_or_partial_evidence() {
    let root = repository("parse-work");
    let contract = serde_json::json!({
        "schema_version": "3.26.0", "components": [], "rules": []
    });
    std::fs::write(
        root.join("architecture-contract.json"),
        contract.to_string(),
    )
    .unwrap();
    let text = format!("{}0{};", "(".repeat(50_000), ")".repeat(50_000));
    std::fs::write(root.join("src/deep.ts"), text).unwrap();
    let mut out = Vec::new();
    let (code, reason) = crate::write_response(
        crate::scan_answer,
        request(&root).to_string().as_bytes(),
        &mut out,
    );
    assert_eq!(code, 3, "{reason:?}");
    assert!(reason.is_none());
    let response: Value = serde_json::from_slice(&out).unwrap();
    let frame = &response["frame"];
    assert_eq!(frame["outcome"], "refused");
    assert_eq!(frame["refusal_kind"], "parse_work_limit");
    assert!(frame["reason"].as_str().unwrap().contains("deep.ts"));
    assert!(frame.get("status").is_none());
    assert!(frame.get("collection_gaps").is_none());
}
#[test]
fn refused_rules_do_not_start_any_collector() {
    let root = repository("refusal-before-collector");
    let contract = serde_json::json!({
        "schema_version": "2.1.0",
        "components": [],
        "rules": [{
            "id": "REFUSED",
            "kind": "allowed_dependency",
            "source": "app.a",
            "target": "app.b",
            "rationale": "The rule is not supported.",
            "provenance": ["README.md"],
            "decided_by": "architect"
        }]
    });
    std::fs::write(
        root.join("architecture-contract.json"),
        contract.to_string(),
    )
    .unwrap();
    for language in ["python", "typescript", "dart", "rust"] {
        std::fs::write(
            root.join("archkeel.toml"),
            format!(
                "[scan]\nlanguage = \"{language}\"\nroots = [\"src\"]\nnamespace = \"app\"\ncontract = \"architecture-contract.json\"\n"
            ),
        )
        .unwrap();
        let reason = assert_refusal(&request(&root), "contract", "allowed_dependency");
        assert!(reason.contains("REFUSED"), "{language}: {reason}");
        assert!(
            reason.contains("requires and public"),
            "{language}: {reason}"
        );
    }
}

#[test]
fn retired_items_in_the_root_or_a_mount_do_not_start_a_collector() {
    let root = repository("retired-items");
    let request = request(&root);
    let mut cases = Vec::new();
    let mut component = mount("inside.json");
    component.as_object_mut().unwrap().remove("inside");
    for field in ["role", "namespace", "capability_id"] {
        let mut contract = empty_contract();
        let mut item = component.clone();
        item[field] = Value::Null;
        contract["components"] = json!([item]);
        cases.push((field, contract));
    }
    for field in [
        "spot_owners",
        "paths",
        "modules",
        "public_commands",
        "review_scopes",
        "capabilities",
        "context_roots",
        "context_roots_provenance",
        "window_approvals",
    ] {
        let mut contract = empty_contract();
        contract["declarations"] = json!({(field): []});
        cases.push((field, contract));
    }
    for field in [
        "authored_by",
        "decided_by",
        "approved_by",
        "premise_id",
        "path",
        "entry_digest",
    ] {
        let mut contract = empty_contract();
        contract["declarations"] = json!({"trojan_horse_reach": [{(field): "old"}]});
        cases.push(("trojan_horse_reach approvals are retired", contract));
    }
    let mut retired_rule = empty_contract();
    retired_rule["rules"] = json!([{"kind": "boundary_types"}]);
    cases.push(("boundary_types", retired_rule));

    let mut mounted = empty_contract();
    mounted["components"] = json!([mount("inside.json")]);
    for (expected, body) in cases {
        write_contract(&root, "architecture-contract.json", &body);
        assert_refusal(&request, "contract", expected);

        write_contract(&root, "architecture-contract.json", &mounted);
        write_contract(&root, "inside.json", &body);
        let reason = assert_refusal(&request, "contract", expected);
        assert!(reason.contains("inside.json"), "{reason}");
    }
}
