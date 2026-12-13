// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_contract::DeclaredType as T;

use super::{compare, compare_async_return};
use crate::signature_annotation::{compare_for, Compared as C, Language::TypeScript};

fn name(text: &str) -> T {
    T::Name(text.to_owned())
}

#[test]
fn builtins_and_named_types_map() {
    for (declared, ts) in [
        ("bool", "boolean"),
        ("integer", "number"),
        ("number", "number"),
        ("text", "string"),
        ("bytes", "Uint8Array"),
        ("unit", "void"),
        ("unit", "undefined"),
        ("unit", "null"),
        ("unit", "void | undefined"),
        ("unit", "null | (undefined | null)"),
        ("text", "(string)"),
        ("Order", "Order"),
        ("shop.Order", "Models.Order"),
        ("Element", "JSX.Element"),
    ] {
        assert_eq!(compare(&name(declared), ts), C::Same, "{declared} vs {ts}");
        assert_eq!(compare_for(TypeScript, &name(declared), ts), C::Same);
    }
}

#[test]
fn optional_unions_and_parenthesized_nullish_map() {
    let opt = T::Optional(Box::new(name("text")));
    for ts in [
        "string | null",
        "string | undefined",
        "string | null | undefined",
        "undefined | string | null",
        "(string | null)",
        "string | (null | undefined)",
        "(string | null) | undefined",
        "((string) | (null | (undefined)))",
    ] {
        assert_eq!(compare(&opt, ts), C::Same, "{ts}");
    }
    assert_eq!(compare(&opt, "string"), C::Differ);
    assert_eq!(compare(&opt, "string | number"), C::Differ);
    assert_eq!(compare(&opt, "number | null"), C::Differ);
    assert_eq!(compare(&opt, "number | (null | undefined)"), C::Differ);
    assert_eq!(compare(&opt, "string | Alias"), C::Unmapped);
    assert_eq!(compare(&opt, "string | number | null"), C::Unmapped);
    assert_eq!(
        compare(&opt, "(string | number) | (null | undefined)"),
        C::Unmapped
    );
    assert_eq!(compare(&opt, "null | undefined"), C::Unmapped);
    assert_eq!(
        compare(&T::Optional(Box::new(name("Order"))), "Order | null"),
        C::Same
    );
    assert_eq!(
        compare(&T::Optional(Box::new(name("Order"))), "Order"),
        C::Unmapped
    );
}

#[test]
fn collections_maps_and_tuples_map() {
    let opt = T::Optional(Box::new(name("text")));
    let list = T::List(Box::new(name("text")));
    for ts in [
        "string[]",
        "readonly string[]",
        "Array<string>",
        "ReadonlyArray<string>",
    ] {
        assert_eq!(compare(&list, ts), C::Same, "{ts}");
    }
    assert_eq!(
        compare(&T::List(Box::new(opt)), "(string | null)[]"),
        C::Same
    );
    assert_eq!(compare(&list, "number[]"), C::Differ);
    assert_eq!(compare(&list, "string"), C::Differ);

    let map = T::Map(Box::new(name("text")), Box::new(name("integer")));
    for ts in [
        "Record<string, number>",
        "Map<string, number>",
        "ReadonlyMap<string, number>",
    ] {
        assert_eq!(compare(&map, ts), C::Same, "{ts}");
    }
    assert_eq!(compare(&map, "Record<number, string>"), C::Differ);

    let tuple = T::Tuple(vec![name("text"), name("integer")]);
    for ts in [
        "[string, number]",
        "readonly [string, number]",
        "[string, number,]",
    ] {
        assert_eq!(compare(&tuple, ts), C::Same, "{ts}");
    }
    assert_eq!(
        compare(&T::List(Box::new(tuple.clone())), "[string, number][]"),
        C::Same
    );
    assert_eq!(compare(&tuple, "[string]"), C::Differ);
    assert_eq!(compare(&tuple, "[string, boolean]"), C::Differ);
}

#[test]
fn conflicting_builtins_differ() {
    assert_eq!(compare(&name("text"), "number"), C::Differ);
    assert_eq!(compare(&name("text"), "string | null"), C::Differ);
    assert_eq!(compare(&name("text"), "string | number"), C::Differ);
    assert_eq!(compare(&name("text"), "Promise<string>"), C::Differ);
    assert_eq!(compare(&name("Order"), "string"), C::Differ);
    assert_eq!(compare(&name("Order"), "Order | null"), C::Differ);
    assert_eq!(compare(&name("Order"), "Invoice"), C::Unmapped);
    assert_eq!(
        compare(
            &T::Tuple(vec![name("text"), name("integer")]),
            "[unknown, string]"
        ),
        C::Differ
    );
}

#[test]
fn async_promise_returns_unwrap_and_check() {
    assert_eq!(
        compare_async_return(&name("text"), "Promise<string>"),
        C::Same
    );
    assert_eq!(
        compare_async_return(&name("text"), "(Promise<string>)"),
        C::Same
    );
    assert_eq!(
        compare_async_return(&name("text"), "((Promise<(string)>))"),
        C::Same
    );
    assert_eq!(
        compare_async_return(&name("text"), "(Promise<number>)"),
        C::Differ
    );
    assert_eq!(
        compare_async_return(&name("text"), "(Promise<string>) | (Promise<number>)"),
        C::Differ
    );
    assert_eq!(
        compare_async_return(&name("unit"), "Promise<void>"),
        C::Same
    );
    assert_eq!(
        compare_async_return(&T::List(Box::new(name("text"))), "Promise<string[]>"),
        C::Same
    );
    assert_eq!(
        compare_async_return(
            &T::Optional(Box::new(name("Order"))),
            "Promise<Order | null>"
        ),
        C::Same
    );
    assert_eq!(
        compare_async_return(&name("text"), "Promise<number>"),
        C::Differ
    );
    assert_eq!(compare_async_return(&name("text"), "string"), C::Differ);
    assert_eq!(
        compare_async_return(&name("text"), "CustomPromise<string>"),
        C::Unmapped
    );
    assert_eq!(
        compare_async_return(&name("text"), "Promise<unknown>"),
        C::Unmapped
    );
    assert_eq!(
        compare_async_return(&name("text"), "Promise<A> | Promise<B>"),
        C::Differ
    );
}

#[test]
fn unknown_and_complex_ts_forms_stay_unmapped() {
    for ts in [
        "any",
        "unknown",
        "never",
        "object",
        "symbol",
        "bigint",
        "Partial<Order>",
        "Set<string>",
        "React.FC<Props>",
        "mymod.string",
        "A & B",
        "(x: string) => number",
        "{ id: string }",
        "'admin'",
        "42",
        "keyof Order",
        "Order['id']",
        "string |",
        "Array<",
        "readonly Order",
    ] {
        assert_eq!(compare(&name("text"), ts), C::Unmapped, "{ts}");
    }
    assert_eq!(
        compare(
            &T::Result(Box::new(name("Order")), Box::new(name("Err"))),
            "Order"
        ),
        C::Unmapped
    );
}
