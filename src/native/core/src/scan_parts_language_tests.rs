// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The topology languages of a mixed-profile scan.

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
