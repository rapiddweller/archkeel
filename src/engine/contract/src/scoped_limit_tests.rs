// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use crate::node6_parse::parse_node6;
use serde_json::json;

#[test]
fn scoped_file_limits_round_trip_and_refuse_invalid_applications() {
    let mut node = json!({"schema":"archkeel-contract-6","id":"app","responsibilities":["Check."],
        "rules":[{"id":"SIZE","rationale":"Limit size.","provenance":["README.md"],"decided_by":"architect"}]});
    let local = json!({"scope":{"module":"app.a"},"max_lines":400});
    let row = &mut node["rules"][0];
    row["kind"] = json!("file_size");
    row["source"] = json!({"include":["src/**/*.ts"]});
    row["max_lines"] = json!(500);
    row["applications"] = json!([local]);
    for effect in ["measure", "warn", "enforce"] {
        node["rules"][0]["effect"] = json!(effect);
        let parsed = parse_node6(node.to_string().as_bytes(), true).unwrap();
        let projected = crate::node6_projection::project(&parsed).unwrap();
        assert_eq!(crate::is_binding(&projected.rules[0]), effect == "enforce");
        let written = serde_json::to_value(crate::node_write::Rules(&projected.rules)).unwrap();
        assert_eq!(written, node["rules"]);
    }
    for bad in [
        json!([]),
        json!([local, local]),
        json!([{"scope":{"module":"a","component":"b"},"max_lines":1}]),
        json!([{"scope":{"component":"b"},"max_lines":501}]),
        json!([{"scope":{"module":"x"},"max_lines":0}]),
    ] {
        node["rules"][0]["applications"] = bad;
        assert!(parse_node6(node.to_string().as_bytes(), true).is_err());
    }
}
