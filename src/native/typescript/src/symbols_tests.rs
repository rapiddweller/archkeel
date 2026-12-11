// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_facts::data::{CallableData, ClassData, ValueData};
use archkeel_facts::envelope::Reply;
use archkeel_facts::nullable::Nullable;
use archkeel_facts::protocol::Version;
use archkeel_facts::vocab::{ClassKind, InventoryStatus, MemberKind, MethodKind};
use archkeel_facts::{IntoSection, Record, SymbolFact};
use archkeel_snapshot::test_tree::Tree;

use crate::collect::tests::{provenance, request};

pub(super) fn reply_of(files: &[(&str, &str)]) -> Reply {
    let mut all = vec![("tsconfig.json", "{}")];
    all.extend_from_slice(files);
    let tree = Tree::new(&all);
    let req = request(&tree, true);
    let mut bytes = Vec::new();
    crate::reply(&req, provenance(), Version::V9, &mut bytes).expect("compressed reply");
    assert!(!bytes.is_empty());
    crate::typed_reply(&req, provenance(), Version::V9).expect("typed reply")
}

pub(super) fn symbols(reply: &Reply) -> &[Record<SymbolFact>] {
    reply
        .facts
        .sections
        .iter()
        .find_map(SymbolFact::records)
        .expect("symbols section")
}

pub(super) fn find_symbol<'a>(
    records: &'a [Record<SymbolFact>],
    name: &str,
) -> &'a Record<SymbolFact> {
    records
        .iter()
        .find(|r| match &r.data {
            SymbolFact::Class(d) => d.name == name && d.parent.is_none(),
            SymbolFact::Function(d) => d.name == name,
            SymbolFact::Method(d) => d.name == name,
            SymbolFact::Constant(d)
            | SymbolFact::TypeAlias(d)
            | SymbolFact::Binding(d)
            | SymbolFact::Alias(d)
            | SymbolFact::DynamicBinding(d)
            | SymbolFact::StaticConstant(d)
            | SymbolFact::Macro(d)
            | SymbolFact::Attribute(d) => d.name == name && d.parent.is_none(),
        })
        .expect("missing symbol")
}

pub(super) fn find_in_module<'a>(
    records: &'a [Record<SymbolFact>],
    module: &str,
    name: &str,
) -> &'a Record<SymbolFact> {
    records
        .iter()
        .find(|r| match &r.data {
            SymbolFact::Class(d) => d.module.as_str() == module && d.name == name,
            SymbolFact::Function(d) | SymbolFact::Method(d) => {
                d.module.as_str() == module && d.name == name
            }
            SymbolFact::Constant(d)
            | SymbolFact::TypeAlias(d)
            | SymbolFact::Binding(d)
            | SymbolFact::Alias(d)
            | SymbolFact::DynamicBinding(d)
            | SymbolFact::StaticConstant(d)
            | SymbolFact::Macro(d)
            | SymbolFact::Attribute(d) => d.module.as_str() == module && d.name == name,
        })
        .expect("missing symbol in module")
}

pub(super) fn as_fn(record: &Record<SymbolFact>) -> &CallableData {
    match &record.data {
        SymbolFact::Function(data) | SymbolFact::Method(data) => Some(data),
        _ => None,
    }
    .expect("expected callable")
}

pub(super) fn as_class(record: &Record<SymbolFact>) -> &ClassData {
    match &record.data {
        SymbolFact::Class(data) => Some(data),
        _ => None,
    }
    .expect("expected class")
}

pub(super) fn as_value(record: &Record<SymbolFact>) -> &ValueData {
    match &record.data {
        SymbolFact::Constant(d)
        | SymbolFact::TypeAlias(d)
        | SymbolFact::Binding(d)
        | SymbolFact::Alias(d) => Some(d),
        _ => None,
    }
    .expect("expected value data")
}

#[test]
fn exported_functions_async_arrows_and_react_components() {
    let reply = reply_of(&[(
        "src/Button.tsx",
        r#"
interface Props { label: string; }
export function greet(name: string, count?: number): string {
    return name;
}
export const fetchItems = async (limit: number, ...tags: string[]): Promise<string[]> => {
    return tags;
};
export const Button = (props: Props): JSX.Element => {
    return <button>{props.label}</button>;
};
export const Card: React.FC<Props> = (props) => <div>{props.label}</div>;
"#,
    )]);
    let records = symbols(&reply);

    let greet = as_fn(find_symbol(records, "greet"));
    let greet_params: Vec<(&str, Option<&str>)> = greet
        .parameters
        .iter()
        .map(|p| (p.name.as_str(), p.annotation.as_deref()))
        .collect();
    assert_eq!(
        (
            greet.visibility_detail.kind.as_str(),
            greet.is_async,
            greet.returns.as_deref(),
            greet.signature_complete,
            greet_params.as_slice(),
        ),
        (
            "public",
            None,
            Some("string"),
            Some(true),
            &[("name", Some("string")), ("count", Some("number"))][..],
        )
    );

    let fetch = as_fn(find_symbol(records, "fetchItems"));
    assert_eq!(
        (
            fetch.visibility_detail.kind.as_str(),
            fetch.is_async,
            fetch.returns.as_deref(),
            fetch.parameters.len(),
            fetch.parameters[1].name.as_str(),
            fetch.parameters[1].kind.as_str(),
            fetch.parameters[1].annotation.as_deref(),
        ),
        (
            "public",
            Some(true),
            Some("Promise<string[]>"),
            2,
            "tags",
            "varargs",
            Some("string[]"),
        )
    );

    let button = as_fn(find_symbol(records, "Button"));
    assert_eq!(
        (
            button.visibility_detail.kind.as_str(),
            button.returns.as_deref(),
            button.parameters[0].name.as_str(),
            button.parameters[0].annotation.as_deref(),
        ),
        ("public", Some("JSX.Element"), "props", Some("Props"))
    );

    let card = as_fn(find_symbol(records, "Card"));
    assert_eq!(
        (
            card.visibility_detail.kind.as_str(),
            &card.annotation,
            card.parameters[0].name.as_str(),
            card.parameters[0].annotation.as_deref(),
            card.returns.as_deref(),
        ),
        (
            "public",
            &Nullable::Value("React.FC<Props>".to_owned()),
            "props",
            None,
            None,
        )
    );
}

#[test]
fn class_members_visibility_and_honest_inventories() {
    let reply = reply_of(&[(
        "src/service.ts",
        r#"
export abstract class BaseService {
    public readonly id: string;
    protected retries: number = 3;
    private secret: string;
    #internalCount: number = 0;

    constructor(public name: string, private token: string) {
        this.id = name;
        this.secret = token;
    }

    public async run(input: string): Promise<void> {}
    static create(name: string): BaseService { throw new Error(name); }
}

export class DynamicBag {
    [key: string]: unknown;
    known: number = 1;
    [Symbol.iterator]() {}
}
"#,
    )]);
    let records = symbols(&reply);

    let base = as_class(find_symbol(records, "BaseService"));
    assert_eq!(base.class_kind, Some(ClassKind::Class));
    assert_eq!(base.visibility_detail.kind, "public");
    let field_names: Vec<(&str, Option<&str>, &str)> = base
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
        field_names,
        [
            ("id", Some("string"), "public"),
            ("retries", Some("number"), "protected"),
            ("secret", Some("string"), "private"),
            ("#internalCount", Some("number"), "private"),
            ("name", Some("string"), "public"),
            ("token", Some("string"), "private"),
        ]
    );
    assert!(base
        .member_inventories
        .iter()
        .all(|inv| inv.status == InventoryStatus::Complete && inv.reason.is_none()));

    let ctor = as_fn(find_symbol(records, "constructor"));
    let run = as_fn(find_symbol(records, "run"));
    let create = as_fn(find_symbol(records, "create"));
    assert_eq!(
        (
            ctor.method_kind,
            &ctor.receiver_parameter,
            run.method_kind,
            run.is_async,
            run.visibility_detail.kind.as_str(),
            create.method_kind,
            &create.receiver_parameter,
        ),
        (
            Some(MethodKind::Constructor),
            &Nullable::Value("this".to_owned()),
            Some(MethodKind::Instance),
            Some(true),
            "public",
            Some(MethodKind::Static),
            &Nullable::Absent,
        )
    );

    let bag = as_class(find_symbol(records, "DynamicBag"));
    assert!(bag
        .member_inventories
        .iter()
        .all(|i| i.status == InventoryStatus::Partial && i.reason.is_some()));
    assert!(bag
        .member_inventories
        .iter()
        .any(|i| i.kind == MemberKind::Attribute));
    assert!(bag
        .member_inventories
        .iter()
        .any(|i| i.kind == MemberKind::Method));
}

#[test]
fn interfaces_type_aliases_enums_and_constants() {
    let reply = reply_of(&[(
        "src/types.ts",
        r#"
export interface User {
    id: string;
    find(query: string): User | null;
}

export interface CallableMap {
    (key: string): number;
    [idx: string]: unknown;
}

export type UserId = string;

export enum Role {
    Admin = "admin",
    Guest = "guest",
}

export const API_VERSION: string = "v1";
"#,
    )]);
    let records = symbols(&reply);

    let user = as_class(find_symbol(records, "User"));
    let find_method = as_fn(find_symbol(records, "find"));
    assert_eq!(
        (
            user.class_kind,
            user.attribute_declarations.len(),
            user.attribute_declarations[0].name.as_str(),
            user.attribute_declarations[0].annotation.as_deref(),
            find_method.method_kind,
            find_method.returns.as_deref(),
        ),
        (
            Some(ClassKind::Protocol),
            1,
            "id",
            Some("string"),
            Some(MethodKind::Instance),
            Some("User | null"),
        )
    );
    assert!(user
        .member_inventories
        .iter()
        .all(|inv| inv.status == InventoryStatus::Complete));

    let callable = as_class(find_symbol(records, "CallableMap"));
    assert!(callable
        .member_inventories
        .iter()
        .all(|inv| inv.status == InventoryStatus::Partial));

    let alias = as_value(find_symbol(records, "UserId"));
    let role = as_class(find_symbol(records, "Role"));
    let api_ver = as_value(find_symbol(records, "API_VERSION"));
    assert_eq!(
        (
            alias.alias.as_deref(),
            alias.visibility_detail.kind.as_str(),
            role.class_kind,
            role.enum_members.as_deref(),
            role.attribute_declarations[0].literal_value.as_deref(),
            &api_ver.annotation,
            api_ver.visibility_detail.kind.as_str(),
        ),
        (
            Some("string"),
            "public",
            Some(ClassKind::Enum),
            Some(&["Admin".to_owned(), "Guest".to_owned()][..]),
            Some("\"admin\""),
            &Nullable::Value("string".to_owned()),
            "public",
        )
    );
}

#[test]
fn visibility_boundaries_reexports_and_external_wildcard_gap() {
    let reply = reply_of(&[
        (
            "src/core.ts",
            r#"
function privateHelper(x: number): number { return x; }
function exportedLater(x: number): number { return x + 1; }
function aliasedLocal(): void {}
export { exportedLater, aliasedLocal as publicAlias };
export default function mainEntry(): void {}
"#,
        ),
        (
            "src/barrel.ts",
            r#"
export { exportedLater as renamed } from "./core";
export * from "./core";
"#,
        ),
        (
            "src/ext.ts",
            r#"
export * from "external-pkg";
"#,
        ),
        (
            "node_modules/external-pkg/package.json",
            r#"{"name":"external-pkg","main":"index.js"}"#,
        ),
        ("node_modules/external-pkg/index.js", "exports.x = 1;\n"),
    ]);
    let records = symbols(&reply);

    let core_priv = as_fn(find_in_module(
        records,
        "shop.src.core_x2e_ts",
        "privateHelper",
    ));
    assert_eq!(core_priv.visibility_detail.kind, "private");

    let core_exp = as_fn(find_in_module(
        records,
        "shop.src.core_x2e_ts",
        "exportedLater",
    ));
    assert_eq!(core_exp.visibility_detail.kind, "public");

    let aliased_local = as_fn(find_in_module(
        records,
        "shop.src.core_x2e_ts",
        "aliasedLocal",
    ));
    assert_eq!(aliased_local.visibility_detail.kind, "private");

    let public_alias = as_value(find_in_module(
        records,
        "shop.src.core_x2e_ts",
        "publicAlias",
    ));
    assert_eq!(public_alias.visibility_detail.kind, "public");
    assert_eq!(
        public_alias.alias.as_deref(),
        Some("shop.src.core_x2e_ts.aliasedLocal")
    );

    let main_entry = as_fn(find_in_module(records, "shop.src.core_x2e_ts", "mainEntry"));
    assert_eq!(main_entry.visibility_detail.kind, "private");

    let default_alias = as_value(find_in_module(records, "shop.src.core_x2e_ts", "default"));
    assert_eq!(default_alias.visibility_detail.kind, "public");
    assert_eq!(
        default_alias.alias.as_deref(),
        Some("shop.src.core_x2e_ts.mainEntry")
    );

    let renamed = as_value(find_in_module(records, "shop.src.barrel_x2e_ts", "renamed"));
    assert_eq!(
        renamed.alias.as_deref(),
        Some("shop.src.core_x2e_ts.exportedLater")
    );

    let barrel_star = as_value(find_in_module(
        records,
        "shop.src.barrel_x2e_ts",
        "publicAlias",
    ));
    assert_eq!(
        barrel_star.alias.as_deref(),
        Some("shop.src.core_x2e_ts.publicAlias")
    );

    // Wildcard re-export from ./core expanded publicAlias & exportedLater onto barrel.
    assert!(records.iter().any(|r| {
        matches!(&r.data, SymbolFact::Alias(d) if d.module.as_str() == "shop.src.barrel_x2e_ts" && d.name == "publicAlias")
    }));
    // External wildcard re-export records an honest symbol gap instead of guessing.
    assert!(reply.facts.coverage.gaps.iter().any(|g| {
        g.title
            .contains("Cannot enumerate wildcard re-exports from external package: external-pkg")
    }));
}
