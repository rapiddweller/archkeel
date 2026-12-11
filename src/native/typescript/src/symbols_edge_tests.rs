// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_facts::data::ClassData;
use archkeel_facts::nested::Parameter;
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::{InventoryStatus, MemberKind};
use archkeel_facts::{Record, SymbolFact};

use super::tests::{as_class, as_fn, as_value, find_in_module, find_symbol, reply_of, symbols};

fn inv_status(class: &ClassData, kind: MemberKind) -> InventoryStatus {
    class
        .member_inventories
        .iter()
        .find(|inv| inv.kind == kind)
        .expect("missing member inventory")
        .status
}

fn assert_param(
    param: &Parameter,
    name: &str,
    kind: &str,
    annotation: Option<&str>,
    default: Option<&str>,
) {
    assert_eq!(param.name, name);
    assert_eq!(param.kind, kind);
    assert_eq!(param.annotation.as_deref(), annotation);
    assert_eq!(param.default.as_deref(), default);
    assert!(param.default_known);
}

fn accessors_for(records: &[Record<SymbolFact>], qualified: &str) -> Vec<Option<String>> {
    records
        .iter()
        .filter_map(|r| match &r.data {
            SymbolFact::Method(m) if m.qualified_name == qualified => Some(m.accessor_kind.clone()),
            _ => None,
        })
        .collect()
}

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

#[test]
fn optional_and_default_parameters_in_functions_and_overloads() {
    let reply = reply_of(&[(
        "src/params.ts",
        r#"
export function build(req: string, opt?: number, def: boolean = true, bare?, ...rest: string[]): void {}
export function withBoth(x?: string = "hi"): void {}
export function overloadSig(value: string, locale?: string): string;
export function overloadSig(value: string, locale?: string): string { return value; }
export const arrowOpt = (a: string, b?: number): string => a;
"#,
    )]);
    let records = symbols(&reply);

    let build = as_fn(find_symbol(records, "build"));
    assert_eq!(build.parameters.len(), 5);
    assert_param(
        &build.parameters[0],
        "req",
        "positional",
        Some("string"),
        None,
    );
    assert_param(
        &build.parameters[1],
        "opt",
        "positional",
        Some("number"),
        Some("?"),
    );
    assert_param(
        &build.parameters[2],
        "def",
        "positional",
        Some("boolean"),
        Some("true"),
    );
    assert_param(&build.parameters[3], "bare", "positional", None, Some("?"));
    assert_param(
        &build.parameters[4],
        "rest",
        "varargs",
        Some("string[]"),
        None,
    );

    let both = as_fn(find_symbol(records, "withBoth"));
    assert_param(
        &both.parameters[0],
        "x",
        "positional",
        Some("string"),
        Some("\"hi\""),
    );

    let overloads: Vec<_> = records
        .iter()
        .filter(|r| matches!(&r.data, SymbolFact::Function(d) if d.name == "overloadSig"))
        .collect();
    assert_eq!(overloads.len(), 2);
    for rec in overloads {
        let f = as_fn(rec);
        assert_param(
            &f.parameters[0],
            "value",
            "positional",
            Some("string"),
            None,
        );
        assert_param(
            &f.parameters[1],
            "locale",
            "positional",
            Some("string"),
            Some("?"),
        );
    }

    let arrow = as_fn(find_symbol(records, "arrowOpt"));
    assert_param(
        &arrow.parameters[0],
        "a",
        "positional",
        Some("string"),
        None,
    );
    assert_param(
        &arrow.parameters[1],
        "b",
        "positional",
        Some("number"),
        Some("?"),
    );
}

#[test]
fn optional_parameters_in_methods_and_constructors() {
    let reply = reply_of(&[(
        "src/method_params.ts",
        r#"
export interface Searchable {
    find(query: string, limit?: number): string[];
}

export abstract class Service {
    constructor(public id?: string) {}
    abstract run(mode?: string): void;
}
"#,
    )]);
    let records = symbols(&reply);

    let iface_find = as_fn(find_symbol(records, "find"));
    assert_param(
        &iface_find.parameters[0],
        "query",
        "positional",
        Some("string"),
        None,
    );
    assert_param(
        &iface_find.parameters[1],
        "limit",
        "positional",
        Some("number"),
        Some("?"),
    );

    let ctor = as_fn(find_symbol(records, "constructor"));
    assert_param(
        &ctor.parameters[0],
        "id",
        "positional",
        Some("string"),
        Some("?"),
    );

    let service = as_class(find_symbol(records, "Service"));
    assert_eq!(service.attribute_declarations.len(), 1);
    assert_eq!(service.attribute_declarations[0].name, "id");
    assert_eq!(
        service.attribute_declarations[0].annotation.as_deref(),
        Some("string")
    );

    let run = as_fn(find_symbol(records, "run"));
    assert_param(
        &run.parameters[0],
        "mode",
        "positional",
        Some("string"),
        Some("?"),
    );
}

#[test]
fn optional_interface_and_class_fields_keep_exact_names_and_types() {
    let reply = reply_of(&[(
        "src/fields.ts",
        r#"
export interface Config {
    host: string;
    port?: number;
    label?;
}

export class Options {
    timeout?: number;
    readonly tag?: string;
}
"#,
    )]);
    let records = symbols(&reply);

    let config = as_class(find_symbol(records, "Config"));
    let config_fields: Vec<(&str, Option<&str>, &str)> = config
        .attribute_declarations
        .iter()
        .map(|f| {
            (
                f.name.as_str(),
                f.annotation.as_deref(),
                f.visibility.kind.as_str(),
            )
        })
        .collect();
    assert_eq!(
        config_fields,
        [
            ("host", Some("string"), "public"),
            ("port", Some("number"), "public"),
            ("label", None, "public"),
        ]
    );
    assert_eq!(
        inv_status(config, MemberKind::Attribute),
        InventoryStatus::Complete
    );

    let options = as_class(find_symbol(records, "Options"));
    let option_fields: Vec<(&str, Option<&str>)> = options
        .attribute_declarations
        .iter()
        .map(|f| (f.name.as_str(), f.annotation.as_deref()))
        .collect();
    assert_eq!(
        option_fields,
        [("timeout", Some("number")), ("tag", Some("string"))]
    );
    assert_eq!(
        inv_status(options, MemberKind::Attribute),
        InventoryStatus::Complete
    );
}

#[test]
fn class_and_interface_getters_mark_fields_partial() {
    let reply = reply_of(&[(
        "src/accessors.ts",
        r#"
export class Account {
    private _id: string = "";
    get id(): string { return this._id; }
    set id(v: string) { this._id = v; }
    ping(): void {}
}

export abstract class AbstractAccount {
    abstract get code(): number;
}

export interface HasId {
    get id(): string;
}
"#,
    )]);
    let records = symbols(&reply);

    let account = as_class(find_symbol(records, "Account"));
    assert_eq!(
        inv_status(account, MemberKind::Attribute),
        InventoryStatus::Partial
    );
    assert_eq!(
        inv_status(account, MemberKind::Method),
        InventoryStatus::Complete
    );
    assert_eq!(
        accessors_for(records, "shop.src.accessors_x2e_ts.Account.id"),
        [Some("get".to_owned()), Some("set".to_owned())]
    );

    let abs = as_class(find_symbol(records, "AbstractAccount"));
    assert_eq!(
        inv_status(abs, MemberKind::Attribute),
        InventoryStatus::Partial
    );
    assert_eq!(
        inv_status(abs, MemberKind::Method),
        InventoryStatus::Complete
    );
    assert_eq!(
        as_fn(find_symbol(records, "code")).accessor_kind.as_deref(),
        Some("get")
    );

    let has_id = as_class(find_symbol(records, "HasId"));
    assert_eq!(
        inv_status(has_id, MemberKind::Attribute),
        InventoryStatus::Partial
    );
    assert_eq!(
        inv_status(has_id, MemberKind::Method),
        InventoryStatus::Complete
    );
    assert_eq!(
        accessors_for(records, "shop.src.accessors_x2e_ts.HasId.id"),
        [Some("get".to_owned())]
    );
}

#[test]
fn plain_and_computed_methods_keep_exact_inventory_boundaries() {
    let reply = reply_of(&[(
        "src/computed.ts",
        r#"
export class PlainMethodsOnly {
    getValue(): string { return ""; }
}

export class ComputedGetter {
    get [Symbol.toStringTag](): string { return "X"; }
}

export class ComputedMethodOnly {
    [Symbol.iterator](): void {}
}
"#,
    )]);
    let records = symbols(&reply);

    let plain = as_class(find_symbol(records, "PlainMethodsOnly"));
    assert_eq!(
        inv_status(plain, MemberKind::Attribute),
        InventoryStatus::Complete
    );
    assert_eq!(
        inv_status(plain, MemberKind::Method),
        InventoryStatus::Complete
    );
    assert_eq!(as_fn(find_symbol(records, "getValue")).accessor_kind, None);

    let comp_get = as_class(find_symbol(records, "ComputedGetter"));
    assert_eq!(
        inv_status(comp_get, MemberKind::Attribute),
        InventoryStatus::Partial
    );
    assert_eq!(
        inv_status(comp_get, MemberKind::Method),
        InventoryStatus::Partial
    );

    let comp_method = as_class(find_symbol(records, "ComputedMethodOnly"));
    assert_eq!(
        inv_status(comp_method, MemberKind::Attribute),
        InventoryStatus::Complete
    );
    assert_eq!(
        inv_status(comp_method, MemberKind::Method),
        InventoryStatus::Partial
    );
}
