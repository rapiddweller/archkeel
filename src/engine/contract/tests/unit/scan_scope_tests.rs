// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use crate::grammar::parse::parse_node6;
use crate::NODE6_SCHEMA;

fn node(scan: &str) -> String {
    format!(
        r#"{{"schema":"{NODE6_SCHEMA}","id":"shop","responsibilities":[],
            "forbidden_responsibilities":[],"scan":{scan}}}"#
    )
}

#[test]
fn scan_scope_rejects_bad_paths_and_unknown_keys() {
    for input in [
        r#"{"language":"rust","roots":["../x"],"namespace":""}"#,
        r#"{"language":"rust","roots":[],"namespace":""}"#,
        r#"{"language":"rust","roots":["src"],"namespace":"","extra":true}"#,
        r#"{"language":"rust","roots":["src"],"namespace":"","tsconfig":"/x"}"#,
    ] {
        assert!(parse_node6(node(input).as_bytes(), true).is_err());
    }
    let input = r#"{"language":"future","roots":["."],"namespace":""}"#;
    assert!(parse_node6(node(input).as_bytes(), true).is_ok());
}
