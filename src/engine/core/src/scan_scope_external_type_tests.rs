// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Namespace holds belong to the run and rules that read the foreign reference (#2534).

use super::{commit_all, empty_repo, frame, fs, json, Value};

#[test]
fn an_explicit_imported_standard_type_resolves_once_without_changing_layout() {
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
    assert_opaque_binding_gap(&external);
    add_consumers(&root);
    let consumers = scan(&contract);
    assert_eq!(consumers["rules"]["ENGINE-LAYOUT"][1], "PASS");
    assert_consumer_gaps(&consumers);
    contract["types"] =
        json!([{"kind":"external","name":"PythonRandom","reference":"random:Random"}]);
    let referenced = scan(&contract);
    assert_reference_gaps(&referenced);
    contract["rules"].as_array_mut().unwrap().push(json!({
        "id":"REQ", "kind":"complete_requires", "rationale":"Only grant the ports in use.",
        "decided_by":"architect", "provenance":["README.md"]
    }));
    let checked = scan(&contract);
    assert_checked_reference(&checked);
    for (reference, cause) in [
        ("example.one:Random", "local module"),
        ("random:Randmo", "external symbol"),
        ("missing:Unknown", "external symbol"),
    ] {
        let mut invalid = contract.clone();
        invalid["types"][0]["reference"] = json!(reference);
        let result = scan(&invalid);
        assert_eq!(result["rules"]["ENGINE-LAYOUT"][1], "PASS");
        assert_eq!(result["status"], "UNKNOWN");
        let gaps = result["gaps"].as_array().unwrap();
        assert_eq!(gaps.len(), 1, "{gaps:?}");
        let reason = gaps[0]["reason"].as_str().unwrap();
        assert!(
            reason.contains("/types/0/reference") && reason.contains(cause),
            "{reason}"
        );
    }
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

fn assert_reference_gaps(referenced: &Value) {
    assert_eq!(referenced["rules"]["ENGINE-LAYOUT"][1], "PASS");
    let gaps = referenced["gaps"].as_array().unwrap();
    assert_eq!(gaps.len(), 1, "{gaps:?}");
    assert!(gaps[0]["subject"]
        .as_str()
        .unwrap()
        .contains("S8 member conformity"));
    assert_eq!(referenced["status"], "UNKNOWN");
}

fn assert_checked_reference(checked: &Value) {
    assert_eq!(
        checked["rules"]["REQ"][1], "PASS",
        "{}",
        checked["rule_holds"]
    );
    assert_eq!(checked["gaps"], json!([]));
    assert_eq!(checked["status"], "PASS");
}

#[test]
fn identical_unresolved_references_keep_both_authoring_sites() {
    let root = empty_repo("external-type-sites");
    fs::write(
        root.join("archkeel.toml"),
        "[scan]\nroots = ['example']\nnamespace = 'example'\n",
    )
    .unwrap();
    let node = |id| json!({"schema":"archkeel-contract-6","id":id,"responsibilities":["Describe the shared type."]});
    fs::write(root.join(".archkeel.json"), node("example").to_string()).unwrap();
    for id in ["first", "second"] {
        let dir = root.join("example").join(id);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("__init__.py"), "from random import Random\n").unwrap();
        let mut child = node(id);
        child["types"] =
            json!([{"kind":"external","name":"PythonRandom","reference":"random:Randmo"}]);
        fs::write(dir.join(".archkeel.json"), child.to_string()).unwrap();
    }
    commit_all(&root);
    let result = frame(&json!({"protocol":"archkeel-core-scan-2","mode":"verification","root":root.to_str().unwrap(),"config_optional":true})).0;
    let gaps = result["gaps"].as_array().unwrap();
    assert_eq!(gaps.len(), 2, "{gaps:?}");
    for id in ["first", "second"] {
        let site = format!("example/{id}/.archkeel.json/types/0/reference");
        assert!(
            gaps.iter()
                .any(|g| g["reason"].as_str().unwrap().contains(&site)),
            "{gaps:?}"
        );
    }
}

#[test]
fn external_reference_never_publishes_a_foreign_module() {
    let root = empty_repo("external-reference");
    fs::create_dir_all(root.join("example")).unwrap();
    fs::write(
        root.join("archkeel.toml"),
        "[scan]\nroots = ['example']\nnamespace = 'example'\n",
    )
    .unwrap();
    let request = json!({"protocol":"archkeel-core-scan-2","mode":"verification","root":root.to_str().unwrap(),"config_optional":true});
    fs::write(root.join("README.md"), "# Review imports.\n").unwrap();
    let scan = |import: &str, reference: &str| {
        fs::write(root.join("example/__init__.py"), import).unwrap();
        let doc = json!({"schema":"archkeel-contract-6","id":"example","responsibilities":["Supply one type."],
           "rules":[{"id":"REQ","kind":"complete_requires","decided_by":"architect","rationale":"Only grant the ports in use.","provenance":["README.md"]}],
           "types":[{"kind":"external","name":"Foreign","reference":reference}]});
        fs::write(root.join(".archkeel.json"), doc.to_string()).unwrap();
        commit_all(&root);
        frame(&request).0
    };
    for (import, reference, cause) in [
        ("import random", "random:Random", "external symbol"),
        (
            "from random import Random",
            "random:SystemRandom",
            "external symbol",
        ),
        ("from random import seed", "random:seed", "external symbol"),
        (
            "from random import Randmo",
            "random:Randmo",
            "external symbol",
        ),
        (
            "from missing import Unknown",
            "missing:Unknown",
            "external symbol",
        ),
        (
            "from random import Random",
            "example:Random",
            "local module",
        ),
    ] {
        let result = scan(import, reference);
        assert_eq!(result["status"], "UNKNOWN", "{}", result["gaps"]);
        let gaps = result["gaps"].as_array().unwrap();
        assert_eq!(gaps.len(), 1, "{gaps:?}");
        let reason = gaps[0]["reason"].as_str().unwrap();
        assert!(
            reason.contains("/types/0/reference")
                && reason.contains(reference)
                && reason.contains(cause),
            "{reason}"
        );
    }
    for (import, reference) in [
        ("from random import Random as R", "random:Random"),
        ("from fractions import Fraction", "fractions:Fraction"),
    ] {
        let result = scan(import, reference);
        assert_eq!(result["status"], "PASS", "{reference}: {}", result["gaps"]);
        assert_eq!(result["gaps"], json!([]));
    }
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("src/random.py"), "class Random: pass\n").unwrap();
    fs::write(
        root.join("archkeel.toml"),
        "[scan]\nroots = ['src']\nnamespace = ''\n",
    )
    .unwrap();
    fs::write(root.join("src/main.py"), "from random import Random\n").unwrap();
    let shadowed = scan("from random import Random", "random:Random");
    assert!(
        shadowed["gaps"].as_array().is_some_and(|gaps| gaps
            .iter()
            .any(|g| g["kind"] == "reference.public_owner"
                && g["reason"].as_str().unwrap().contains("/types/0/reference"))),
        "{}",
        shadowed.to_string().chars().take(500).collect::<String>()
    );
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

fn assert_opaque_binding_gap(external: &Value) {
    assert_eq!(external["rules"]["ENGINE-LAYOUT"][1], "PASS", "{external}");
    assert_eq!(external["status"], "UNKNOWN", "{external}");
    assert!(
        external["gaps"]
            .to_string()
            .contains("example /types/0/binding"),
        "{external}"
    );
    assert!(
        !external["scope"]
            .to_string()
            .contains("outside the namespace"),
        "{external}"
    );
}

fn assert_consumer_gaps(consumers: &Value) {
    let gaps = consumers["gaps"].as_array().unwrap();
    assert_eq!(
        gaps.iter()
            .filter(|row| row["kind"] == "reference.public_owner")
            .count(),
        1
    );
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
