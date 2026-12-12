// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Namespace holds belong to the run and rules that read the foreign reference (#2534).

use super::{commit_all, empty_repo, frame, fs, json, Value};

#[test]
fn external_standard_type_leaves_layout_decidable_but_does_not_supply_evidence() {
    let root = empty_repo("external-type-layout");
    fs::create_dir_all(root.join("example/engine")).unwrap();
    for file in [
        "example/__init__.py",
        "example/engine/__init__.py",
        "example/engine/worker.py",
    ] {
        fs::write(root.join(file), "VALUE = True\n").unwrap();
    }
    fs::write(root.join("README.md"), "# Layout fixture\n").unwrap();
    fs::write(
        root.join("archkeel.toml"),
        "[scan]\nroots = [\"example\"]\nnamespace = \"example\"\n",
    )
    .unwrap();
    let mut contract = json!({
        "schema": "archkeel-contract-6",
        "id": "example",
        "responsibilities": ["Own example."],
        "rules": [{
            "id": "ENGINE-LAYOUT",
            "kind": "root_layout",
            "root": "example.engine",
            "allowed_children": ["example.engine.worker"],
            "rationale": "Only the worker belongs here.",
            "provenance": ["README.md"],
            "decided_by": "architect"
        }]
    });
    let request = json!({
        "protocol": "archkeel-core-scan-2",
        "mode": "verification",
        "root": root.to_str().unwrap(),
        "config_optional": true
    });
    let scan = |contract: &Value| {
        fs::write(root.join(".archkeel.json"), contract.to_string()).unwrap();
        commit_all(&root);
        frame(&request).0
    };
    let clean = scan(&contract);
    assert_eq!(clean["rules"]["ENGINE-LAYOUT"][1], "PASS", "{clean}");
    contract["types"] =
        json!([{"kind": "opaque", "name": "PythonRandom", "binding": "random:Random"}]);
    let external = scan(&contract);
    assert_eq!(external["rules"]["ENGINE-LAYOUT"][1], "PASS", "{external}");
    assert_eq!(external["status"], "UNKNOWN", "{external}");
    assert!(
        external["gaps"]
            .to_string()
            .contains("example /types/0/binding"),
        "{external}"
    );
    add_consumers(&root);
    let consumers = scan(&contract);
    assert_eq!(consumers["rules"]["ENGINE-LAYOUT"][1], "PASS");
    assert_consumer_gaps(&consumers);
    assert!(
        !external["scope"]
            .to_string()
            .contains("outside the namespace"),
        "{external}"
    );
    contract["types"] =
        json!([{"kind":"external","name":"PythonRandom","reference":"random:Random"}]);
    let referenced = scan(&contract);
    assert_eq!(referenced["rules"]["ENGINE-LAYOUT"][1], "PASS");
    let held = referenced["gaps"].as_array().unwrap();
    let held: Vec<_> = held
        .iter()
        .filter(|row| row["reason"].as_str().unwrap().contains("random:Random"))
        .collect();
    assert_eq!(held.len(), 1, "{held:?}");
    assert!(held[0]["reason"]
        .as_str()
        .unwrap()
        .contains("/types/0/reference"));
    fs::write(root.join("example/engine/extra.py"), "VALUE = True\n").unwrap();
    let extra = scan(&contract);
    assert_eq!(extra["rules"]["ENGINE-LAYOUT"][1], "FAIL", "{extra}");
    assert_eq!(extra["violations"]["ENGINE-LAYOUT"], 1);
    fs::remove_file(root.join("example/engine/extra.py")).unwrap();
    fs::write(root.join("example/engine/worker.py"), [0xff]).unwrap();
    let unreadable = scan(&contract);
    assert_eq!(
        unreadable["rules"]["ENGINE-LAYOUT"][1], "UNKNOWN",
        "{unreadable}"
    );

    fs::write(root.join("example/engine/worker.py"), "VALUE = True\n").unwrap();
    contract["rules"][0]["root"] = json!("foreign.engine");
    contract["rules"][0]["allowed_children"] = json!(["foreign.engine.worker"]);
    let outside = scan(&contract);
    assert_eq!(outside["rules"]["ENGINE-LAYOUT"][1], "UNKNOWN", "{outside}");
}

#[test]
fn external_reference_never_publishes_a_foreign_module() {
    let root = empty_repo("external-reference");
    fs::create_dir_all(root.join("example")).unwrap();
    fs::write(
        root.join("example/__init__.py"),
        "from random import Random\n",
    )
    .unwrap();
    fs::write(
        root.join("archkeel.toml"),
        "[scan]\nroots = ['example']\nnamespace = 'example'\n",
    )
    .unwrap();
    let request = json!({"protocol":"archkeel-core-scan-2","mode":"verification","root":root.to_str().unwrap(),"config_optional":true});
    for (reference, detail) in [
        ("random:Random", "external symbol"),
        ("random:Randmo", "external symbol"),
        ("missing:Unknown", "external symbol"),
        ("example:Random", "local module"),
    ] {
        let doc = json!({"schema":"archkeel-contract-6","id":"example","responsibilities":["Supply one type."],
           "types":[{"kind":"external","name":"PythonRandom","reference":reference}]});
        fs::write(root.join(".archkeel.json"), doc.to_string()).unwrap();
        commit_all(&root);
        let result = frame(&request).0;
        assert_eq!(result["status"], "UNKNOWN", "{result}");
        let gaps = result["gaps"].as_array().unwrap();
        assert_eq!(gaps.len(), 1, "{gaps:?}");
        assert!(
            gaps[0]["reason"].as_str().unwrap().contains(detail),
            "{gaps:?}"
        );
        assert!(gaps[0]["reason"].as_str().unwrap().contains(reference));
    }
}

fn add_consumers(root: &std::path::Path) {
    for consumer in ["one", "two"] {
        let dir = root.join("example").join(consumer);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("__init__.py"), "from random import Random\n").unwrap();
        let child = json!({
            "schema":"archkeel-contract-6", "id":consumer,
            "responsibilities":["Use the shared type."],
            "requires":[{"component":"example","through":[],"rationale":"Use a type.",
                         "uses":[{"type":"PythonRandom","members":[]}]}]
        });
        fs::write(dir.join(".archkeel.json"), child.to_string()).unwrap();
    }
}

fn assert_consumer_gaps(consumers: &Value) {
    let gaps = consumers["gaps"].as_array().unwrap();
    assert_eq!(
        gaps.iter()
            .filter(|row| row["kind"] == "reference.namespace"
                && row["reason"]
                    .as_str()
                    .unwrap()
                    .contains("example /types/0/binding"))
            .count(),
        3
    );
}
