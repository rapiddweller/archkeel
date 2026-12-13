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
fn run_with_language(name: &str, language: &str, nodes: &[(&str, Value)]) -> Value {
    let repo = repository(name);
    let root: &Path = &repo;
    let tsconfig = if language == "typescript" {
        "tsconfig = \"tsconfig.json\"\n"
    } else {
        ""
    };
    fs::write(
        root.join("archkeel.toml"),
        format!("[scan]\nlanguage = \"{language}\"\nroots = [\"src\"]\nnamespace = \"shop\"\n{tsconfig}"),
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

fn run(name: &str, nodes: &[(&str, Value)]) -> Value {
    run_with_language(name, "typescript", nodes)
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
    let verification = &frame["verification"];
    assert_eq!(verification["coverage"][0]["states"]["source"], "complete");
    assert_eq!(verification["undecided_accesses"], 0);
    assert_eq!(verification["gaps_count"], 0);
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
fn a_required_obligation_enforces_under_complete_requires_and_holds_without_it() {
    let mut covered = authorized();
    covered[0].1["requires"][0]["obligation"] = json!("required");
    let frame = run("v6-x9-covered", &covered);
    assert_eq!(status_of(&frame), ("PASS", "PASS"));

    let mut uncovered = covered;
    uncovered[0].1["rules"] = json!([]);
    let held = run("v6-x9-held", &uncovered);
    assert_eq!(status_of(&held).0, "UNKNOWN");
    assert_eq!(
        unsupported_row(&held, "hygiene:X9 obligation:.archkeel.json"),
        Some("unsupported: the contract hygiene checks X9 obligation: the active checks do not cover all declarations")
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
        Some("unsupported: the contract hygiene checks S8 signature conformity: the active checks do not cover all declarations")
    );
}

/// The rule kind exists in the grammar. Until Eval decides it, it reads UNKNOWN and never PASS; the other rules decide.
#[test]
fn a_signature_conformity_rule_over_no_declared_signature_is_held_and_never_a_pass() {
    let mut nodes = authorized();
    nodes[0].1["rules"].as_array_mut().unwrap().push(
        json!({"id": "SIG", "kind": "signature_conformity",
        "rationale": "A declared signature agrees with the measured one.",
        "provenance": ["docs/architecture/shop.md"], "decided_by": "architect"}),
    );
    let frame = run("v6-sigconf", &nodes);
    // The contract declares no signature: the rule judges nothing, so it is held and never a PASS.
    assert!(
        frame["rule_holds"]["SIG"][0]["reason"]
            .as_str()
            .is_some_and(|text| text.contains("selects no module")),
        "{}",
        frame["rule_holds"]
    );
    assert!(
        frame["rule_holds"].get("REQ").is_none(),
        "{}",
        frame["rule_holds"]
    );
    assert_eq!(status_of(&frame), ("UNKNOWN", "PASS"));
}

#[test]
fn an_item_grant_that_needs_symbol_facts_is_refused_not_passed() {
    let mut nodes = authorized();
    nodes[2].1["provides"] = json!([{"id": "ports", "operations": [{"name": "run", "binding": format!("{LOCAL}:local")}]}]);
    nodes[0].1["requires"] = json!([{"component": "data", "rationale": "Use it.", "through": ["ports.run"]},
        grant("presentation", &[PAGE])]);
    let dart_frame = run_with_language("v6-symbol-dart", "dart", &nodes);
    assert_eq!(dart_frame["outcome"], "refused");
    assert!(
        dart_frame["reason"]
            .as_str()
            .is_some_and(|reason| reason.contains("symbol-level through port")),
        "{}",
        dart_frame["reason"]
    );
    let ts_frame = run("v6-symbol-ts", &nodes);
    assert_eq!(ts_frame["outcome"], "completed", "{ts_frame}");
    assert_eq!(ts_frame["violations"], json!({}), "{ts_frame}");
    assert_ne!(ts_frame["rules"]["REQ"][1], "FAIL", "{ts_frame}");
}

/// The text of a refused scan: a frame with a reason, or an error.
fn refusal_text(root: &Path) -> String {
    match crate::scan_answer(request(root).to_string().as_bytes()) {
        Ok(answered) => Value::Object(answered.frame).to_string(),
        Err(error) => format!("{error:?}"),
    }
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
    fs::write(
        root.join("archkeel.toml"),
        "[scan]\nlanguage = \"typescript\"\nroots = [\"src\"]\nnamespace = \"shop\"\ntsconfig = \"tsconfig.json\"\n",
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
    x9[0].1["rules"] = json!([]);
    x9[0].1["requires"][0]["obligation"] = json!("required");
    let mut signature = authorized();
    signature[1].1["provides"] = json!([{"id": "ports", "operations": [{"name": "load",
        "signature": {"parameters": [], "returns": "bool"}}]}]);
    let mut member = authorized();
    member[1].1["types"] =
        json!([{"kind": "record", "name": "Order", "fields": [{"name": "id", "type": "text"}]}]);
    member[2].1["requires"][0]["uses"] = json!([{"type": "Order", "members": ["id"]}]);
    let unbound = run("v6-member-unbound", &member);
    assert_eq!(unbound["rules"]["S8-CONFORMITY"][1], "UNKNOWN");
    assert!(unbound["rule_holds"]["S8-CONFORMITY"]
        .to_string()
        .contains("binding missing"));
    member[1].1["types"][0]["fields"][0]["omittable"] = json!(true);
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
        "[scan]\nroot = \"..\"\nlanguage = \"typescript\"\nroots = [\"shop/src\"]\nnamespace = \"shop\"\ntsconfig = \"shop/tsconfig.json\"\n",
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

/// A part scan judges the whole tree on the evidence of its own roots. A rule that needs a component outside them
/// reads UNKNOWN from Eval (`needed.rs`), never PASS; the part does not place or withhold a rule.
#[test]
fn a_part_frame_judges_every_rule_and_never_passes_one_whose_components_lie_outside_its_roots() {
    let frame = run_part(
        "part-joined",
        json!([
            rule_of("JOINED", "complete_requires", json!({})),
            rule_of("OWN", "complete_assignment", json!({"source": "shop"})),
        ]),
    );
    assert_eq!(frame["outcome"], "completed", "{frame}");
    for id in ["JOINED", "OWN"] {
        assert!(
            frame["rules"][id].is_array(),
            "{id} has a row: {}",
            frame["rules"]
        );
        assert_ne!(frame["rules"][id][1], "PASS", "{id}: {}", frame["rules"]);
    }
    assert_ne!(frame["status"], "PASS", "{frame}");
}

#[test]
fn typescript_signature_conformity_covers_pass_fail_unknown_and_retires_s8_holds() {
    let sig_rule = rule_of("SIG", "signature_conformity", json!({}));
    let mut root = node("shop");
    root["rules"] = json!([sig_rule]);

    let run_ts = |name: &str, code: &str, binding: &str, ret: &str| {
        let mut dom = publishing("domain", &["shop.src.domain"]);
        dom["provides"] = json!([{
            "id": "api",
            "operations": [{"name": "price", "binding": binding, "signature": {"parameters": [], "returns": ret}}]
        }]);
        dom["types"] = json!([{
            "kind": "record",
            "name": "Item",
            "binding": "shop.src.domain.index_x2e_ts:Item",
            "fields": [{"name": "id", "type": "text"}]
        }]);
        dom["constants"] = json!([{
            "name": "TAG",
            "binding": "shop.src.domain.index_x2e_ts:TAG",
            "type": "text"
        }]);
        let repo = repository(name);
        let r: &Path = &repo;
        fs::write(
            r.join("archkeel.toml"),
            "[scan]\nlanguage = \"typescript\"\nroots = [\"src/domain\"]\nnamespace = \"shop\"\ntsconfig = \"tsconfig.json\"\n",
        )
        .unwrap();
        for f in [
            "src/domain/order.ts",
            "src/data/local.ts",
            "src/presentation/page.ts",
            "src/main.ts",
        ] {
            let _ = fs::remove_file(r.join(f));
        }
        fs::write(r.join("src/domain/index.ts"), code).unwrap();
        for (p, v) in [
            (".archkeel.json", root.clone()),
            ("src/domain/.archkeel.json", dom),
        ] {
            fs::write(r.join(p), v.to_string()).unwrap();
        }
        Value::Object(
            crate::scan_answer(request(r).to_string().as_bytes())
                .expect("ts scan")
                .frame,
        )
    };

    let pass = run_ts(
        "ts-s8-pass",
        "export interface Item { id: string }\nexport const TAG: string = 'ok';\nexport function price(): number { return 1; }\n",
        "shop.src.domain.index_x2e_ts:price",
        "number",
    );
    assert_eq!(pass["rules"]["SIG"][1], "PASS", "{pass}");
    assert!(
        !pass["gaps"].as_array().unwrap().iter().any(|g| {
            g["subject"]
                .as_str()
                .is_some_and(|s| s.starts_with("hygiene:S8"))
        }),
        "S8 holds should retire under active signature_conformity: {}",
        pass["gaps"]
    );

    let fail = run_ts(
        "ts-s8-fail",
        "export interface Item { id: string }\nexport const TAG: string = 'ok';\nexport function price(): string { return 'x'; }\n",
        "shop.src.domain.index_x2e_ts:price",
        "number",
    );
    assert_eq!(fail["rules"]["SIG"][1], "FAIL", "{fail}");

    let unknown = run_ts(
        "ts-s8-unknown",
        "export interface Item { id: string }\nexport const TAG: string = 'ok';\nexport function price() { return 1; }\n",
        "shop.src.domain.index_x2e_ts:price",
        "number",
    );
    assert_eq!(unknown["rules"]["SIG"][1], "UNKNOWN", "{unknown}");
}

#[path = "scan_v6_literals_tests.rs"]
mod literals;

#[path = "scan_v6_facade_tests.rs"]
mod facade;
