// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Profile identity in a mixed-language scan.

use super::parts_tests::{node, summary, verdict, write};
use std::fs;

use serde_json::json;

use super::tests::{fixture_repository, frame, request};

#[test]
fn mixed_topology_publishes_each_modules_collector_language() {
    let root = fixture_repository("mixed-topology-languages", "U-mixed");
    let mut asked = request(&root);
    asked["system"] = json!(true);
    asked["config"] = json!("py/src/p/archkeel.toml");
    asked["topology"] = json!(true);
    let frame = frame(&asked).0;
    let modules = frame["topology"]["modules"]
        .as_array()
        .expect("topology modules");
    for (name, language) in [("py/src/p/x.py", "python"), ("ts/src/t/y.ts", "typescript")] {
        let found = modules
            .iter()
            .find(|row| row["path"] == name)
            .map(|row| &row["language"]);
        assert_eq!(found, Some(&json!(language)), "{name}: {modules:?}");
    }
}

#[test]
fn python_defaults_keep_their_profile_under_a_shared_namespace() {
    let root = fixture_repository("mixed-python-defaults", "U-mixed");
    let config = root.join("ts/src/t/archkeel.toml");
    let ts = fs::read_to_string(&config).unwrap();
    fs::write(config, ts.replace("\"t\"", "\"p.web\"")).unwrap();
    let mut shop = node(&root, ".archkeel.json");
    shop["rules"]
        .as_array_mut()
        .unwrap()
        .retain(|rule| rule["id"] != "PY-NO-ASSERT");
    write(&root, ".archkeel.json", &shop);
    let mut asked = request(&root);
    asked["system"] = json!(true);
    asked["config"] = json!("py/src/p/archkeel.toml");
    let clean = frame(&asked).0;
    let id = "PYTHON-DEFAULT/p/string_literal_compare";
    assert_eq!(verdict(&clean, id), "PASS", "{}", summary(&clean));
    assert_eq!(clean["status"], "PASS", "{}", summary(&clean));
    fs::write(
        root.join("py/src/p/x.py"),
        "def run(x): return x == 'bad'\n",
    )
    .unwrap();
    let bad = frame(&asked).0;
    assert_eq!(verdict(&bad, id), "FAIL", "{}", summary(&bad));
    assert_eq!(
        bad["details"][id][0]["source"],
        "p.x.run (string_literal_compare)"
    );
    shop["contract_mode"] = json!("structural");
    write(&root, ".archkeel.json", &shop);
    let structural = frame(&asked).0;
    assert_eq!(structural["status"], "PASS", "{}", summary(&structural));
    assert!(structural["rules"].get(id).is_none());
    assert_eq!(structural["engineering"].as_object().unwrap().len(), 5);
    let observation = &structural["engineering"][id];
    assert_eq!(observation["complete"], true);
    assert_eq!(
        observation["sites"][0]["fact_ids"],
        bad["details"][id][0]["fact_ids"]
    );
    assert_eq!(
        observation["sites"][0]["evidence"],
        bad["details"][id][0]["evidence"]
    );
}
