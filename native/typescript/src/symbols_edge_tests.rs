// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::InventoryStatus;
use archkeel_facts::SymbolFact;

use super::tests::{as_class, as_fn, as_value, find_in_module, find_symbol, reply_of, symbols};

#[test]
fn unannotated_exported_functions_stay_unmeasured() {
    let reply = reply_of(&[(
        "src/untyped.ts",
        r#"
export function compute(a, b) {
    return a + b;
}
export const FLAG = 42;
"#,
    )]);
    let records = symbols(&reply);
    let compute = as_fn(find_symbol(records, "compute"));
    assert_eq!(compute.visibility_detail.kind, "public");
    assert_eq!(compute.returns, None);
    assert_eq!(compute.returns_evidence_id, None);
    assert_eq!(compute.parameters.len(), 2);
    assert_eq!(compute.parameters[0].annotation, None);
    assert_eq!(compute.parameters[1].annotation, None);

    let flag = as_value(find_symbol(records, "FLAG"));
    assert_eq!(flag.annotation, Nullable::Absent);
}

#[test]
fn overloads_namespaces_decorators_and_default_values() {
    let reply = reply_of(&[(
        "src/extra.ts",
        r#"
export function parse(v: string): number;
export function parse(v: number): number;
export function parse(v: string | number): number { return 0; }

export namespace Tools {
    export function helper(x: string): void {}
}

function sealed(_target: unknown) {}

@sealed
export class Decorated {
    name: string = "";
}

export default 42;
"#,
    )]);
    let records = symbols(&reply);
    let parses: Vec<_> = records
        .iter()
        .filter(|r| matches!(&r.data, SymbolFact::Function(d) if d.name == "parse"))
        .collect();
    assert_eq!(parses.len(), 3);
    assert!(parses
        .iter()
        .all(|r| as_fn(r).source_binding_unique == Some(false)));
    assert!(parses.iter().all(|r| as_fn(r).overloaded == Some(true)));

    let helper = as_fn(find_in_module(records, "shop.src.extra_x2e_ts", "helper"));
    assert_eq!(helper.qualified_name, "shop.src.extra_x2e_ts.Tools.helper");
    assert_eq!(
        helper.parent.as_deref(),
        Some("shop.src.extra_x2e_ts.Tools")
    );

    let decorated = as_class(find_symbol(records, "Decorated"));
    assert!(decorated
        .member_inventories
        .iter()
        .all(|inv| inv.status == InventoryStatus::Partial));

    let default_val = as_value(find_symbol(records, "default"));
    assert_eq!(default_val.visibility_detail.kind, "public");
    assert_eq!(default_val.visibility_detail.spelling, "export default");
}
