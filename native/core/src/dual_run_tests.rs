// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use std::time::Duration;

use archkeel_collect::Identity;
use archkeel_report::Section;
use serde_json::{json, Value};

use super::{answer, hex};
use crate::contract::RunTree;
use crate::dual_run::{ReplyInput, Run, Shared};
use crate::engine::import_level::{import_level_contract, import_level_rule_count};
use crate::engine::tests::{golden_import_contract, golden_profile, golden_reply};

fn request(reply: Option<&[u8]>, sections: &[&str]) -> Value {
    request_with(&import_level_contract(), reply, sections)
}

fn request_with(contract: &str, reply: Option<&[u8]>, sections: &[&str]) -> Value {
    json!({
        "protocol": "archkeel-dual-run-5",
        "case": "c",
        "root": "/r",
        "config": "archkeel.toml",
        "collector_argv": null,
        "contracts": {"architecture-contract.json": contract},
        "reply": reply.map(|bytes| json!({"hex": bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()})),
        "sections": sections,
        "namespace": "shop",
        "profile": golden_profile(),
        "standard_library": [],
        "insides": [],
        "roots": ["src"],
    })
}

fn frame(value: &Value) -> Value {
    answer(value.to_string().as_bytes())
        .map_or(Value::Null, |answered| Value::Object(answered.frame))
}

fn names_a_gap(value: &Value) -> bool {
    answer(value.to_string().as_bytes()).is_ok_and(|answered| answered.names_a_gap)
}

#[test]
fn the_frame_shows_what_the_core_read_and_decides_the_s1_kinds() {
    let reply = golden_reply();
    let got = frame(&request(
        Some(&reply),
        &["metrics", "evidence", "violations"],
    ));
    let contract: Value = serde_json::from_str(&import_level_contract()).unwrap();
    let rule = contract["rules"].as_array().unwrap().first().unwrap();
    assert_eq!(
        got["rule_rationales"][rule["id"].as_str().unwrap()],
        rule["rationale"]
    );
    // The native contract names modules outside the namespace `shop` of the H-typescript reply:
    // the reference engine refuses such a contract, so the scope is not complete and each
    // decided rule is UNKNOWN with its reason (AD-378, AD-450).
    let decided = got["rules"].as_object().cloned().unwrap_or_default();
    assert_eq!(decided.len(), import_level_rule_count());
    assert!(decided.values().all(|value| value[1] == "UNKNOWN"));
    assert_eq!(
        got["explained"]["NATIVE-EXTERNAL-SYN"],
        "incomplete scope: the contract names native.archkeel_facts, which lies outside the namespace"
    );
    assert_eq!(got["status"], "UNKNOWN");
    assert_eq!(got["violations"], json!({}));
    assert_eq!(got["sections"], json!({"violations": []}));
    assert_eq!(
        got["unsupported"]["report"],
        "unsupported: the report payload: slice 0d ports it"
    );
    assert_eq!(
        got["self_test"]["contract"]["rules"]["NATIVE-NO-MODULE-CYCLES"],
        "no_component_cycles"
    );
    assert!(got["self_test"]["reply"]["files"].as_u64().unwrap_or(0) > 0);
    assert_eq!(
        got["unsupported"]["sections"]["metrics"],
        "unsupported: section metrics: slice S10 ports it"
    );
    let rules = got["unsupported"]["rules"]
        .as_object()
        .map_or(0, |rules| rules.len());
    // Slice S7 decides the two cycle rules too: no rule of the native contract is unsupported.
    // AD-466: the one row is the hygiene that a request without documents cannot check.
    assert_eq!(rules, 1);
    assert!(got["unsupported"]["rules"]["hygiene:request"].is_string());
}

#[test]
fn a_reply_of_an_unpinned_external_collector_gives_no_pass() {
    let reply = golden_reply();
    let mut external = request(Some(&reply), &[]);
    external["collector_argv"] = json!(["collector"]);
    let got = frame(&external);
    let why = "incomplete scope: the reply does not come from the bundled collector, and the \
               collector pin is not verified by the core";
    // The native rules also select no module; the producer comes first in the proof.
    assert_eq!(got["explained"]["NATIVE-EXTERNAL-SYN"], why);
}

#[test]
fn a_collector_argv_above_its_limit_is_refused_by_name() {
    let mut long = request(None, &[]);
    long["collector_argv"] = json!(vec!["x"; 65]);
    let error = answer(long.to_string().as_bytes())
        .err()
        .unwrap_or_default();
    assert_eq!(error, "c: collector_argv has more than 64 entries");
    long["collector_argv"] = json!(vec!["x"; 64]);
    assert!(answer(long.to_string().as_bytes()).is_ok());
}

#[test]
fn a_frame_without_rules_is_unknown_even_with_a_complete_scope() {
    let reply = golden_reply();
    let mut empty = request(Some(&reply), &[]);
    let contract = r#"{"schema_version": "2.2.0", "components": [], "rules": []}"#;
    empty["contracts"] = json!({"architecture-contract.json": contract});
    let got = frame(&empty);
    assert_eq!(
        (got["status"].clone(), got["scope"].clone()),
        (json!("UNKNOWN"), json!("complete"))
    );
    // AD-466: the hygiene row of a request without documents holds the run as the gap.
    assert!(
        got["unsupported"]["rules"]["hygiene:request"].is_string(),
        "{got}"
    );
    empty["collector_argv"] = json!(["collector"]);
    let got = frame(&empty);
    assert_eq!(got["status"], "UNKNOWN");
    assert_eq!(
        got["scope"],
        "incomplete scope: the reply does not come from the bundled collector, and the collector pin is not verified by the core"
    );
    let mut absent = request(None, &[]);
    absent["contracts"] = json!({"architecture-contract.json": contract});
    assert_eq!(frame(&absent)["status"], "UNKNOWN");
}

#[test]
fn a_request_without_a_reply_says_so() {
    let got = frame(&request(None, &[]));
    assert!(got["self_test"]["reply"]["absent"].is_string());
    assert_eq!(got["unsupported"]["sections"], json!({}));
}

#[test]
fn a_wrong_protocol_an_unknown_field_or_an_unknown_section_is_refused() {
    let mut wrong = request(None, &[]);
    wrong["protocol"] = json!("other");
    assert!(answer(wrong.to_string().as_bytes()).is_err());
    let mut extra = request(None, &[]);
    extra["extra"] = json!(1);
    assert!(answer(extra.to_string().as_bytes()).is_err());
    let unknown = request(None, &["transitive_paths"]);
    let refused = answer(unknown.to_string().as_bytes());
    assert_eq!(
        refused.err().as_deref(),
        Some("unknown section transitive_paths")
    );
    let repeated = request(None, &["modules", "violations", "modules"]);
    let refused = answer(repeated.to_string().as_bytes()).err();
    assert_eq!(
        refused.as_deref(),
        Some("repeated section modules: name each section one time")
    );
}

#[test]
fn hex_reads_bytes_and_refuses_bad_text() {
    assert_eq!(hex("00ff10"), Ok(vec![0, 255, 16]));
    assert!(hex("0").is_err());
    assert!(hex("zz").is_err());
}

#[test]
fn a_frame_with_an_unsupported_or_refused_part_names_a_gap() {
    let reply = golden_reply();
    assert!(names_a_gap(&request(Some(&reply), &["modules"])));
    let mut invalid = request(Some(&reply), &[]);
    invalid["contracts"] = json!({"architecture-contract.json": "not a contract"});
    assert!(names_a_gap(&invalid));
    assert!(frame(&invalid)["self_test"]["contract"]["refused"].is_string());
    let truncated = request(Some(&reply[..reply.len() / 2]), &[]);
    assert!(names_a_gap(&truncated));
    assert!(frame(&truncated)["self_test"]["reply"]["refused"].is_string());
}

#[test]
fn a_request_with_a_baseline_is_refused_by_the_unknown_field() {
    // The baseline is retired: its key is no field of the request, so the request is refused by name.
    let reply = golden_reply();
    let mut with_baseline = request(Some(&reply), &["violations"]);
    with_baseline["baseline"] = json!("baseline.json");
    let error = answer(with_baseline.to_string().as_bytes())
        .err()
        .unwrap_or_default();
    assert!(error.contains("unknown field `baseline`"), "{error}");
}

#[test]
fn a_request_of_another_protocol_is_refused_by_its_protocol_name() {
    let mut old = request(None, &["violations"]);
    old["protocol"] = json!("archkeel-dual-run-1");
    if let Some(fields) = old.as_object_mut() {
        fields.remove("namespace");
        fields.remove("profile");
        fields.remove("standard_library");
    }
    let refused = answer(old.to_string().as_bytes()).err();
    assert_eq!(
        refused.as_deref(),
        Some("unknown protocol archkeel-dual-run-1")
    );
}

#[test]
fn settings_of_another_profile_are_refused_by_name_and_give_no_edges() {
    let reply = golden_reply();
    let mut value = request(Some(&reply), &["violations", "dependency_edges"]);
    let edges = &frame(&value)["sections"]["dependency_edges"];
    // Each edge row holds its ranks; the old field `edges` without ranks is gone.
    assert!(edges.as_array().is_some_and(|rows| {
        !rows.is_empty()
            && rows.iter().all(|row| {
                row["data"]["source_rank"].is_u64() && row["data"]["target_rank"].is_u64()
            })
    }));
    assert!(frame(&value)["edges"].is_null());
    value["profile"] = json!("other");
    let got = frame(&value);
    assert!(names_a_gap(&value));
    assert!(got["sections"]["dependency_edges"].is_null());
    assert!(got["unsupported"]["sections"]["dependency_edges"]
        .as_str()
        .is_some_and(|text| text.contains("refused settings: the profile")));
    let reasons = got["unsupported"]["rules"]
        .as_object()
        .cloned()
        .unwrap_or_default();
    assert!(reasons.values().any(|reason| reason
        .as_str()
        .is_some_and(|text| text.contains("refused settings: the profile"))));
}

#[test]
fn the_sections_of_slice_s3_need_no_contract_that_the_core_can_use() {
    let reply = golden_reply();
    let sections = [
        "dependency_edges",
        "modules",
        "packages",
        "cycles",
        "violations",
    ];
    let mut value = request(Some(&reply), &sections);
    value["contracts"] = json!({"architecture-contract.json": "{not a contract"});
    let got = frame(&value);
    for section in ["dependency_edges", "modules", "packages", "cycles"] {
        assert!(got["sections"][section].is_array(), "{section}");
    }
    assert!(got["sections"]["modules"]
        .as_array()
        .is_some_and(|rows| !rows.is_empty()));
    // The violations need the model, so they name the missing contract.
    assert_eq!(
        got["unsupported"]["sections"]["violations"],
        "missing input: no valid contract"
    );
}

fn hex_of(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

const MOUNTING: &str = r#"{"schema_version": "3.14.0", "rules": [], "components": [{"id": "C-a",
  "label": "a", "packages": ["p.a"], "responsibilities": ["Own a."],
  "forbidden_responsibilities": [], "provenance": ["d.md"], "inside": "a.json"}]}"#;
const LEAF: &[u8] = br#"{"schema_version": "3.14.0", "components": [], "rules": []}"#;

#[test]
fn a_tree_names_its_missing_paths_and_assembles_from_the_inside_files_of_the_request() {
    let mut first = request(None, &[]);
    first["contracts"] = json!({"architecture-contract.json": MOUNTING});
    let got = frame(&first);
    assert_eq!(got["self_test"]["contract"], json!({"missing": ["a.json"]}));
    assert!(got["unsupported"]["rules"]
        .as_str()
        .is_some_and(|text| text.ends_with("not sent: a.json")));
    assert!(names_a_gap(&first));
    let mut second = first.clone();
    second["insides"] = json!([{"reference": "a.json", "identity": "a.json", "hex": hex_of(LEAF)}]);
    let got = frame(&second);
    assert_eq!(got["self_test"]["contract"], json!({"rules": {}}));
}

#[test]
fn bad_hex_is_unreadable_and_too_many_files_or_bytes_are_a_named_refusal() {
    let mut bad = request(None, &[]);
    bad["insides"] = json!([{"reference": "a.json", "identity": "a.json", "hex": "zz"}]);
    assert!(answer(bad.to_string().as_bytes()).is_err());
    let mut extra = request(None, &[]);
    extra["insides"] = json!([{"reference": "a", "identity": "a", "hex": "", "more": 1}]);
    assert!(answer(extra.to_string().as_bytes()).is_err());
    // A bound breach is a named refusal of the contract (exit 3), not an unreadable request.
    let mut many = request(None, &[]);
    let one = json!({"reference": "a.json", "identity": "a.json", "hex": ""});
    many["insides"] = Value::Array(vec![one; crate::contract::MAX_INSIDE_FILES + 1]);
    let refused = frame(&many)["self_test"]["contract"]["refused"].clone();
    let text = refused.as_str().unwrap_or_default();
    assert!(
        text.contains("inside contracts; the core reads at most"),
        "{refused}"
    );
    assert!(names_a_gap(&many));
    let mut large = request(None, &[]);
    let digits = "20".repeat(crate::contract::MAX_INSIDE_BYTES + 1);
    large["insides"] = json!([{"reference": "a.json", "identity": "a.json", "hex": digits}]);
    let refused = frame(&large)["self_test"]["contract"]["refused"].clone();
    let text = refused.as_str().unwrap_or_default();
    assert!(text.contains("bytes; the core reads at most"), "{refused}");
    assert!(names_a_gap(&large));
}

#[test]
fn the_protocol_of_version_2_is_refused_by_name() {
    let mut old = request(None, &[]);
    old["protocol"] = json!("archkeel-dual-run-2");
    let error = answer(old.to_string().as_bytes()).err().unwrap_or_default();
    assert_eq!(error, "unknown protocol archkeel-dual-run-2");
}

/// The H-typescript components with one rule that checks the order of `layers`.
fn layered_contract(layers: &[&str]) -> String {
    let mut value = golden_import_contract();
    value["schema_version"] = json!("2.3.0");
    if let Some(components) = value["components"].as_array_mut() {
        for component in components.iter_mut() {
            component["layer"] = component["label"].clone();
        }
    }
    value["rules"] = json!([{"id": "LAYERS", "kind": "layer_order", "rationale": "r",
        "provenance": ["p"], "decided_by": "architect", "layers": layers}]);
    // A first line with text: the evidence cites line 1.
    format!("{value}\n")
}

#[test]
fn a_layer_row_cites_the_contract_file() {
    let reply = golden_reply();
    let contract = layered_contract(&["app", "presentation", "data", "domain"]);
    let before = archkeel_eval::rule_execution_count();
    let got = frame(&request_with(&contract, Some(&reply), &["violations"]));
    assert_eq!(archkeel_eval::rule_execution_count() - before, 1);
    assert_eq!(got["rules"]["LAYERS"], json!(["layer_order", "FAIL"]));
    assert_eq!(got["status"], "FAIL");
    assert_eq!(got["violations"]["LAYERS"], 4);
    let rows = got["sections"]["violations"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let layer: Vec<&Value> = rows
        .iter()
        .filter(|row| row["kind"] == "layer_order")
        .collect();
    assert_eq!(layer.len(), 4);
    // `evidence_id("architecture-contract.json", 1, 1, 0)` of `ir/source_records.py`.
    let evidence = "EVD-6cfe32290010def4";
    assert!(layer
        .iter()
        .all(|row| row["evidence_ids"] == json!([evidence])));
    assert!(layer.iter().all(|row| row["area"] == "components"));
    // An order that every `requires` entry follows passes.
    let contract = layered_contract(&["domain", "data", "presentation", "app"]);
    let got = frame(&request_with(&contract, Some(&reply), &["violations"]));
    assert_eq!(got["rules"]["LAYERS"], json!(["layer_order", "PASS"]));
    // AD-466: each rule passes, and the run still cannot pass: the request reads no provenance
    // document, so its hygiene is a named gap. A later caller of this path cannot open the hole.
    assert_eq!(got["status"], "UNKNOWN", "{got}");
    assert!(got["unsupported"]["rules"]["hygiene:request"].is_string());
}

#[test]
#[ignore = "requires compiler facts; run with ARCHKEEL_ALLOW_BUILD=1"]
fn paired_held_failure_empty_and_named_sections_once() {
    let root = crate::scan::tests::fixture_repository("paired-held-sections", "P-rust-story");
    let identity = Identity {
        root: root.to_str().unwrap(),
        config: "archkeel.toml",
        discover_root: false,
        git_head: None,
        dirty: None,
    };
    let prepared = crate::scan_contracts::preflight(
        &identity,
        1 << 30,
        false,
        false,
        None::<&fn() -> Duration>,
    )
    .unwrap()
    .unwrap();
    let scanned = prepared
        .collector
        .collect(None::<&fn() -> Duration>, false)
        .unwrap();
    let contract = std::fs::read(root.join(".archkeel.json")).unwrap();
    let rule = "RESERVATION-NO-STOCK";
    let mut frames = Vec::new();
    for sections in [vec![], vec![Section::Violations]] {
        let file_sizes =
            crate::scan_contracts::file_sizes(&scanned, &prepared.contracts.0, 1 << 30);
        let collector = scanned.collector();
        let reply = archkeel_store::ingest_typed(scanned.reply.reply().clone()).unwrap();
        let before = archkeel_eval::rule_execution_count();
        // A v6 tree is read from the directories: each run prepares its own tree.
        let (tree, _) = crate::scan_contracts::preflight(
            &identity,
            1 << 30,
            false,
            false,
            None::<&fn() -> Duration>,
        )
        .unwrap()
        .unwrap()
        .contracts;
        let answered = crate::dual_run::run(
            Run {
                case: "paired-held-sections".to_owned(),
                path: ".archkeel.json".to_owned(),
                contract: contract.clone(),
                tree: RunTree::Prepared(Box::new(tree)),
                reply: ReplyInput::Collected(Box::new(Ok(reply))),
                sections: sections.clone(),
                namespace: scanned.namespace.clone(),
                roots: scanned.roots.clone(),
                report: true,
                html: false,
                part_of: None,
                fixed_runtime_load: None,
                topology: false,
                explorer: false,
                base: None::<fn(Option<&archkeel_store::Ingested>, Shared) -> Option<String>>,
                trust: crate::scan::in_process(collector, file_sizes),
                collect: None,
                documents: None,
                sdk_libraries: Vec::new(),
                scope_hold: None,
                entry_points: None,
                part_id: None,
                others: Vec::new(),
            },
            None::<&fn() -> Duration>,
        )
        .unwrap();
        let got = Value::Object(answered.frame);
        let rules = got["self_test"]["contract"]["rules"].as_object().unwrap();
        assert_eq!(
            archkeel_eval::rule_execution_count() - before,
            rules.len(),
            "{got}"
        );
        assert_eq!(got["rules"][rule], json!(["forbidden_dependency", "FAIL"]));
        assert_eq!(got["status"], "FAIL");
        assert!(got["unsupported"]["rules"]["hygiene:request"]
            .as_str()
            .is_some_and(|reason| reason.contains("provenance documents")));
        // AD-3426: no premise stands beside the proven FAIL; its cited site is the evidence.
        assert!(got["rule_holds"].get(rule).is_none(), "{got}");
        let details = got["details"][rule].as_array().unwrap();
        assert_eq!(got["violations"][rule], details.len());
        let cited = details
            .iter()
            .find(|row| row["fact_ids"] == json!(["SITE-12b092a0fa92d7ce"]))
            .unwrap();
        if !sections.is_empty() {
            let rows = got["sections"]["violations"].as_array().unwrap();
            assert!(rows.iter().any(|row| row["id"] == cited["id"]));
        }
        frames.push(got);
    }
    assert_eq!(frames[0]["rules"][rule], frames[1]["rules"][rule]);
    assert_eq!(frames[0]["rule_holds"][rule], frames[1]["rule_holds"][rule]);
    assert_eq!(frames[0]["details"][rule], frames[1]["details"][rule]);
}

/// A further part whose collector the core does not trust holds the whole system, and the hold names the part.
#[test]
fn an_untrusted_part_holds_the_system_and_names_its_id() {
    use super::{join_parts, Collect, ExtraPart, Rows, Trust};
    use crate::contract::ContractInput;
    use archkeel_model::Settings;
    use std::collections::BTreeMap;

    let reply = archkeel_store::ingest_reply(&golden_reply(), 1 << 30).expect("the golden reply");
    let request = serde_json::from_value(json!({
        "protocol_version": "8.0.0",
        "snapshot": {"root": "/r", "git_head": "head", "dirty": false},
        "scope": {"roots": ["src"], "namespace": "app"},
        "resolver": {"language": "python", "phase": "imports"}
    }))
    .unwrap();
    let snapshot =
        serde_json::from_value(json!({"root": "/r", "git_head": "head", "dirty": false})).unwrap();
    let untrusted = ExtraPart {
        id: "beta".to_owned(),
        namespace: "shop".to_owned(),
        reply,
        trust: Trust {
            settings: Settings::new("shop".to_owned(), golden_profile(), Vec::new()),
            gap: Some("the reply names another adapter".to_owned()),
        },
        roots: vec!["src".to_owned()],
        snapshot,
        entry_points: None,
        collect: Collect::Derived {
            request,
            contract_files: BTreeMap::new(),
            target: None,
        },
    };
    let (mut explorer, mut locations, mut gaps) = (Vec::new(), BTreeMap::new(), Vec::new());
    let mut rows = Rows {
        explorer: &mut explorer,
        locations: &mut locations,
        gaps: &mut gaps,
    };
    let input = ContractInput::root(b"{}".to_vec());
    let mut engine = crate::engine::Engine::default();
    let joined = join_parts(
        &mut engine,
        vec![untrusted],
        &mut rows,
        (&input, false, false),
    )
    .unwrap();
    let gap = joined.gap.expect("the untrusted part holds the system");
    assert!(gap.starts_with("part beta: "), "{gap}");
    assert!(gap.contains("the reply names another adapter"), "{gap}");
    assert_eq!(joined.namespaces, ["shop"]);
}
