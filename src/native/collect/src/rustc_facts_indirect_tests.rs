// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The unit receipt carries written rows beside the indirect rows (AD-3415). Each known written row kind is
//! skipped; a kind that no reader knows keeps the unit incomplete.

use super::observe;
use serde_json::{json, Value};
use std::collections::BTreeMap;

fn finished(rows: &[Value]) -> bool {
    observe(rows, &mut BTreeMap::new())
}

fn inventory() -> Value {
    json!({"k": "indirect_inventory", "complete": true, "written": true})
}

#[test]
fn a_written_signature_row_does_not_make_the_unit_incomplete() {
    let rows = [
        inventory(),
        json!({"k": "signature_type", "module": 0, "at": 0, "type": {}}),
    ];
    assert!(finished(&rows));
}

#[test]
fn an_unknown_row_kind_keeps_the_unit_incomplete() {
    let rows = [inventory(), json!({"k": "no_reader_knows_this"})];
    assert!(!finished(&rows));
}
