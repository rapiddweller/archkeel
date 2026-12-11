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
        !external["scope"]
            .to_string()
            .contains("outside the namespace"),
        "{external}"
    );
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
