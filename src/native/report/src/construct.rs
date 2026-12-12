// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The original evidence of forbidden-construct rows (AD-408).

use archkeel_eval::ConstructViolation;
use serde_json::{json, Value};

/// The canonical decoded row of a forbidden construct. It carries no verdict or PASS claim.
pub(crate) fn construct_row(row: &ConstructViolation) -> Value {
    let data = match &row.selector {
        Some(selector) => json!({
            "source": row.source, "selector_role": selector.role(),
            "receiver": selector.receiver().as_text(), "member": selector.member(),
            "literal": selector.literal()
        }),
        None => json!({"source": row.source, "construct": row.construct}),
    };
    json!({"id": row.id, "evidence_class": "VIOLATION", "area": "type_architecture",
        "kind": "forbidden_construct", "subjects": [row.owner],
        "evidence_ids": row.evidence, "rule_ids": [row.rule], "fact_ids": row.facts,
        "provenance": row.provenance, "data": data})
}
