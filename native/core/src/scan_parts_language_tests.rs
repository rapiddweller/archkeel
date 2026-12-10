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
        let row = modules
            .iter()
            .find(|row| row["path"] == name)
            .unwrap_or_else(|| panic!("{name}: {modules:?}"));
        assert_eq!(row["language"], language, "{row}");
    }
}
