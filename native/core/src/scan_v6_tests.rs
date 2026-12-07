// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! A repository with marker-6 documents, run through the real scan entry (`answer`): the collector reads
//! the sources, the core reads the directory contract, Eval judges (S9).

use std::fs;
use std::path::Path;

use serde_json::{json, Value};

use super::tests::{repository, request};

const REPO: &str = "shop.src.domain.repository_x2e_ts";
const INDEX: &str = "shop.src.domain.index_x2e_ts";
const LOCAL: &str = "shop.src.data.local_x2e_ts";
const PAGE: &str = "shop.src.presentation.page_x2e_ts";

fn node(id: &str) -> Value {
    json!({"schema": "archkeel-contract-6", "id": id, "responsibilities": ["Own its directory."]})
}

fn publishing(id: &str, modules: &[&str]) -> Value {
    let mut item = node(id);
    item["modules"] = json!(modules);
    item
}

fn grant(component: &str, modules: &[&str]) -> Value {
    json!({"component": component, "rationale": "Use it.", "through": [], "modules": modules})
}

/// The root node: the rules, and the grants of the root component.
fn root() -> Value {
    let mut root = node("app");
    root["rules"] = json!([
        {"id": "REQ", "kind": "complete_requires", "rationale": "Use only where granted.",
         "provenance": ["docs/architecture/shop.md"], "decided_by": "architect"},
        {"id": "ASSIGN", "kind": "complete_assignment", "source": "shop", "rationale": "Every module has an owner.",
         "provenance": ["docs/architecture/shop.md"], "decided_by": "architect"}
    ]);
    root["requires"] = json!([grant("data", &[LOCAL]), grant("presentation", &[PAGE])]);
    root
}

/// Every crossing of the shop has a grant to a published module.
fn authorized() -> Vec<(&'static str, Value)> {
    let mut data = publishing("data", &[LOCAL]);
    data["requires"] = json!([grant("domain", &[REPO])]);
    let mut presentation = publishing("presentation", &[PAGE]);
    presentation["requires"] = json!([grant("domain", &[INDEX, REPO])]);
    vec![
        (".archkeel.json", root()),
        (
            "src/domain/.archkeel.json",
            publishing("domain", &[REPO, INDEX]),
        ),
        ("src/data/.archkeel.json", data),
        ("src/presentation/.archkeel.json", presentation),
    ]
}

/// A copy of the H-typescript fixture whose contract is the marker-6 tree `nodes`.
fn run(name: &str, nodes: &[(&str, Value)]) -> Value {
    let repo = repository(name);
    let root: &Path = &repo;
    let _ = fs::remove_file(root.join("architecture-contract.json"));
    fs::write(
        root.join("archkeel.toml"),
        "[scan]\nlanguage = \"typescript\"\nroots = [\"src\"]\nnamespace = \"shop\"\ncontract = \".archkeel.json\"\ntsconfig = \"tsconfig.json\"\n",
    )
    .unwrap();
    for (path, value) in nodes {
        let file = root.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, value.to_string()).unwrap();
    }
    let answered =
        crate::scan_answer(request(root).to_string().as_bytes()).expect("the scan answers");
    Value::Object(answered.frame)
}

fn status_of(frame: &Value) -> (&str, &str) {
    (
        frame["status"].as_str().unwrap_or(""),
        frame["rules"]["REQ"][1].as_str().unwrap_or(""),
    )
}

fn unsupported_row<'a>(frame: &'a Value, key: &str) -> Option<&'a str> {
    frame["unsupported"]["rules"][key].as_str()
}

#[test]
fn an_authorized_repository_passes_through_the_real_entry() {
    let frame = run("v6-pass", &authorized());
    assert_eq!(status_of(&frame), ("PASS", "PASS"));
    assert_eq!(frame["violations"], json!({}));
    assert_eq!(frame["unsupported"]["rules"], json!({}));
}

#[test]
fn an_unauthorized_import_fails_at_its_site() {
    let mut nodes = authorized();
    nodes[2].1["requires"] = json!([]);
    let frame = run("v6-fail", &nodes);
    assert_eq!(status_of(&frame), ("FAIL", "FAIL"));
    assert_eq!(frame["violations"], json!({"REQ": 2}));
    let sites: Vec<(&str, &str, &str, &str)> = frame["details"]["REQ"]
        .as_array()
        .expect("the violations of REQ")
        .iter()
        .map(|row| {
            (
                row["source"].as_str().unwrap_or(""),
                row["target"].as_str().unwrap_or(""),
                row["source_component"].as_str().unwrap_or(""),
                row["cause"].as_str().unwrap_or(""),
            )
        })
        .collect();
    assert_eq!(
        sites,
        [
            (
                "shop.src.data.local_x2e_ts",
                "shop.src.domain.repository_x2e_ts",
                "data",
                "undeclared component dependency"
            ),
            (
                "shop.src.data.remote_x2e_ts",
                "shop.src.domain.repository_x2e_ts",
                "data",
                "undeclared component dependency"
            ),
        ]
    );
}

#[test]
fn a_required_obligation_gives_the_named_unknown_x9() {
    let mut nodes = authorized();
    nodes[0].1["requires"][0]["obligation"] = json!("required");
    let frame = run("v6-x9", &nodes);
    assert_eq!(status_of(&frame), ("UNKNOWN", "PASS"));
    assert_eq!(
        unsupported_row(&frame, "hygiene:X9 obligation:.archkeel.json"),
        Some("unsupported: the contract hygiene checks X9 obligation: no slice ports them yet")
    );
}

#[test]
fn a_declared_signature_that_no_check_reads_gives_the_named_unknown_s8() {
    let mut nodes = authorized();
    nodes[1].1["provides"] = json!([{"id": "ports", "operations": [{"name": "load",
        "signature": {"parameters": [], "returns": "bool"}}]}]);
    let frame = run("v6-s8", &nodes);
    assert_eq!(status_of(&frame), ("UNKNOWN", "PASS"));
    assert_eq!(
        unsupported_row(&frame, "hygiene:S8 signature conformity:.archkeel.json"),
        Some("unsupported: the contract hygiene checks S8 signature conformity: no slice ports them yet")
    );
}

#[test]
fn an_item_grant_that_needs_symbol_facts_is_refused_not_passed() {
    let mut data = node("data");
    data["provides"] = json!([{"id": "ports", "operations": [{"name": "run", "binding": format!("{LOCAL}:local")}]}]);
    let mut nodes = authorized();
    nodes[2].1 = data;
    nodes[0].1["requires"] = json!([{"component": "data", "rationale": "Use it.", "through": ["ports.run"]},
        grant("presentation", &[PAGE])]);
    let frame = run("v6-symbol", &nodes);
    assert_eq!(frame["outcome"], "refused");
    assert!(
        frame["reason"]
            .as_str()
            .is_some_and(|reason| reason.contains("symbol-level through port")),
        "{}",
        frame["reason"]
    );
}

/// The text of a refused scan: a frame with a reason, or an error.
fn refusal_text(root: &Path) -> String {
    match crate::scan_answer(request(root).to_string().as_bytes()) {
        Ok(answered) => Value::Object(answered.frame).to_string(),
        Err(error) => format!("{error:?}"),
    }
}

#[test]
fn a_marker_6_contract_at_another_configured_path_is_refused() {
    let repo = repository("v6-nested");
    let root: &Path = &repo;
    fs::create_dir_all(root.join("docs/sub")).unwrap();
    fs::write(
        root.join("docs/sub/.archkeel.json"),
        authorized()[0].1.to_string(),
    )
    .unwrap();
    fs::write(
        root.join("archkeel.toml"),
        "[scan]\nlanguage = \"typescript\"\nroots = [\"src\"]\nnamespace = \"shop\"\ncontract = \"docs/sub/.archkeel.json\"\ntsconfig = \"tsconfig.json\"\n",
    )
    .unwrap();
    let text = refusal_text(root);
    assert!(
        text.contains("must be the repository root .archkeel.json, not docs/sub/.archkeel.json"),
        "{text}"
    );
}

#[test]
fn a_flat_contract_is_the_one_authority_and_a_stray_marker_6_root_is_not_read() {
    let plain = repository("v6-flat");
    let flat = Value::Object(
        crate::scan_answer(request(&plain).to_string().as_bytes())
            .expect("the flat run")
            .frame,
    );
    let stray = repository("v6-stray");
    fs::write(stray.join(".archkeel.json"), authorized()[0].1.to_string()).unwrap();
    // Even a malformed marker-6 file at the root is not read: the configuration names the flat file.
    fs::create_dir_all(stray.join("src/domain")).unwrap();
    fs::write(stray.join("src/domain/.archkeel.json"), "{ not json").unwrap();
    let with = Value::Object(
        crate::scan_answer(request(&stray).to_string().as_bytes())
            .expect("the flat run")
            .frame,
    );
    assert_eq!(flat["status"], with["status"]);
    assert_eq!(flat["rules"], with["rules"]);
    assert_eq!(flat["violations"], with["violations"]);
}

#[cfg(unix)]
#[test]
fn an_unreadable_node_is_a_named_refusal_not_a_silent_skip() {
    use std::os::unix::fs::PermissionsExt;
    let repo = repository("v6-unreadable");
    let root: &Path = &repo;
    for (path, value) in authorized() {
        let file = root.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, value.to_string()).unwrap();
    }
    fs::remove_file(root.join("architecture-contract.json")).unwrap();
    fs::write(
        root.join("archkeel.toml"),
        "[scan]\nlanguage = \"typescript\"\nroots = [\"src\"]\nnamespace = \"shop\"\ncontract = \".archkeel.json\"\ntsconfig = \"tsconfig.json\"\n",
    )
    .unwrap();
    let node = root.join("src/data/.archkeel.json");
    fs::set_permissions(&node, fs::Permissions::from_mode(0o000)).unwrap();
    let text = refusal_text(root);
    fs::set_permissions(&node, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(text.contains("directory contract"), "{text}");
}

#[test]
fn each_hold_type_gives_one_named_row() {
    let mut x9 = authorized();
    x9[0].1["requires"][0]["obligation"] = json!("required");
    let mut signature = authorized();
    signature[1].1["provides"] = json!([{"id": "ports", "operations": [{"name": "load",
        "signature": {"parameters": [], "returns": "bool"}}]}]);
    let mut member = authorized();
    member[1].1["types"] =
        json!([{"kind": "record", "name": "Order", "fields": [{"name": "id", "type": "text"}]}]);
    member[2].1["requires"][0]["uses"] = json!([{"type": "Order", "members": ["id"]}]);
    for (name, nodes, row) in [
        ("x9", x9, "hygiene:X9 obligation:.archkeel.json"),
        (
            "signature",
            signature,
            "hygiene:S8 signature conformity:.archkeel.json",
        ),
        (
            "member",
            member,
            "hygiene:S8 member conformity:.archkeel.json",
        ),
    ] {
        let frame = run(&format!("v6-hold-{name}"), &nodes);
        assert_eq!(frame["status"], "UNKNOWN", "{name}");
        let rows: Vec<&String> = frame["unsupported"]["rules"]
            .as_object()
            .expect("rows")
            .keys()
            .collect();
        assert_eq!(rows, [row], "{name}");
    }
}

/// Codex #2496 P2. The frame binds the bytes of every contract file that the scan read, children included:
/// a child grant that changes during the collection must change the frame binding.
#[test]
fn the_frame_binds_every_node_file_with_its_digest() {
    let nodes = authorized();
    let frame = run("v6-bound", &nodes);
    let files = &frame["self_test"]["collect"]["contract_files"];
    for (path, value) in &nodes {
        let digest = archkeel_facts::identity::sha256_hex(value.to_string().as_bytes());
        assert_eq!(
            files[*path].as_str(),
            Some(digest.as_str()),
            "{path} is bound: {files}"
        );
    }
}

/// The H-typescript shop as a PART of a system: every file of the fixture moves into `shop/`, whose
/// `archkeel.toml` is the configuration of the part; the root of the repository holds the contract tree.
fn run_part(name: &str, rules: Value) -> Value {
    let repo = repository(name);
    let root: &Path = &repo;
    let _ = fs::remove_file(root.join("architecture-contract.json"));
    let _ = fs::remove_file(root.join("archkeel.toml"));
    fs::create_dir_all(root.join("shop")).unwrap();
    for entry in fs::read_dir(root).unwrap() {
        let name = entry.unwrap().file_name();
        if name != ".git" && name != "shop" {
            fs::rename(root.join(&name), root.join("shop").join(&name)).unwrap();
        }
    }
    fs::write(
        root.join("shop/archkeel.toml"),
        "[scan]\nroot = \"..\"\nlanguage = \"typescript\"\nroots = [\"shop/src\"]\nnamespace = \"shop\"\ncontract = \".archkeel.json\"\ntsconfig = \"shop/tsconfig.json\"\n",
    )
    .unwrap();
    let mut system = node("system");
    system["rules"] = rules;
    fs::write(root.join(".archkeel.json"), system.to_string()).unwrap();
    fs::write(root.join("shop/.archkeel.json"), node("shop").to_string()).unwrap();
    let mut asked = request(root);
    asked["config"] = json!("shop/archkeel.toml");
    let answered = crate::scan_answer(asked.to_string().as_bytes()).expect("the scan answers");
    Value::Object(answered.frame)
}

fn rule_of(id: &str, kind: &str, fields: Value) -> Value {
    let mut rule = json!({"id": id, "kind": kind, "rationale": "Keep it.", "provenance": ["docs/architecture/shop.md"], "decided_by": "architect"});
    for (key, value) in fields.as_object().into_iter().flatten() {
        rule[key] = value.clone();
    }
    rule
}

/// Review of #2520 (H2): a part frame never carries a verdict for a joined rule. The rule is a named UNKNOWN in the
/// frame, and the status of the part is not a PASS because of it.
#[test]
fn a_part_frame_names_a_joined_rule_as_unknown_and_gives_it_no_verdict() {
    let frame = run_part(
        "part-joined",
        json!([
            rule_of("JOINED", "complete_requires", json!({})),
            rule_of("OWN", "complete_assignment", json!({"source": "shop"})),
        ]),
    );
    assert_eq!(frame["outcome"], "completed", "{frame}");
    assert!(
        frame["rules"].get("JOINED").is_none(),
        "no verdict for a joined rule: {}",
        frame["rules"]
    );
    let named = frame["unsupported"]["rules"]["JOINED"]
        .as_str()
        .unwrap_or_default();
    assert!(
        named.contains("judged on the system frame, not by this part"),
        "{frame}"
    );
    // The rule of the part's own namespace is judged here.
    assert!(frame["rules"].get("OWN").is_some(), "{}", frame["rules"]);
    assert_ne!(
        frame["status"], "PASS",
        "a part with a withheld rule never passes: {frame}"
    );
}
