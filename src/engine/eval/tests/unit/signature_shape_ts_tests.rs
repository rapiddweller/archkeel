// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_contract::DeclaredType as T;
use archkeel_facts::type_shape::{Binding, Family, TypeShape, Unproven};

use crate::signature_annotation::{
    compare_for, Compared as C, Dialect, Language::TypeScript, Written,
};
use crate::type_names::{Identity, Names};

fn compare(declared: &T, found: &TypeShape) -> C {
    super::compare(declared, found, &Names::default())
}

fn compare_async_return(declared: &T, found: &TypeShape) -> C {
    super::compare_async_return(declared, found, &Names::default())
}

// The builders write the shapes that the TypeScript collector publishes for the written forms.

pub(super) fn prim(name: &str) -> TypeShape {
    TypeShape::Primitive {
        text: name.to_owned(),
        name: name.to_owned(),
    }
}

pub(super) fn nothing() -> TypeShape {
    TypeShape::Nothing {}
}

pub(super) fn dynamic(name: &str) -> TypeShape {
    TypeShape::Dynamic {
        text: name.to_owned(),
        name: name.to_owned(),
    }
}

pub(super) fn library(name: &str) -> TypeShape {
    TypeShape::Named {
        text: name.to_owned(),
        binding: Binding::Builtin {
            target: name.to_owned(),
        },
    }
}

/// A type of the scan under the name `written`, bound by the compiler to the symbol `symbol`.
pub(super) fn bound(written: &str, symbol: &str) -> TypeShape {
    TypeShape::Named {
        text: written.to_owned(),
        binding: Binding::Defined {
            target: format!("src/models.ts#{symbol}"),
            definition_id: None,
        },
    }
}

pub(super) fn user(name: &str) -> TypeShape {
    bound(name, name)
}

pub(super) fn unproven(text: &str) -> TypeShape {
    TypeShape::Named {
        text: text.to_owned(),
        binding: Binding::Unproven {
            cause: Unproven::UnsupportedForm,
        },
    }
}

fn sequence(family: Family, name: &str, args: Vec<TypeShape>) -> TypeShape {
    TypeShape::Collection {
        text: name.to_owned(),
        family,
        name: name.to_owned(),
        args,
        open_end: false,
    }
}

pub(super) fn array(element: TypeShape) -> TypeShape {
    sequence(Family::Sequence, "Array", vec![element])
}

pub(super) fn tuple(items: Vec<TypeShape>) -> TypeShape {
    sequence(Family::Tuple, "Tuple", items)
}

pub(super) fn record(key: TypeShape, value: TypeShape) -> TypeShape {
    TypeShape::Collection {
        text: "Record".to_owned(),
        family: Family::Mapping,
        name: "Record".to_owned(),
        args: vec![key, value],
        open_end: false,
    }
}

pub(super) fn union(arms: Vec<TypeShape>) -> TypeShape {
    TypeShape::Union {
        text: "union".to_owned(),
        arms,
    }
}

pub(super) fn promise(inner: TypeShape) -> TypeShape {
    TypeShape::Applied {
        text: "Promise".to_owned(),
        head: Box::new(library("Promise")),
        args: vec![inner],
    }
}

fn name(text: &str) -> T {
    T::Name(text.to_owned())
}

#[test]
fn builtins_and_named_types_map() {
    for (declared, found) in [
        ("bool", prim("boolean")),
        ("integer", prim("number")),
        ("number", prim("number")),
        ("text", prim("string")),
        ("bytes", library("Uint8Array")),
        ("unit", prim("void")),
        ("unit", nothing()),
        ("unit", union(vec![prim("void"), nothing()])),
        (
            "unit",
            union(vec![nothing(), union(vec![nothing(), nothing()])]),
        ),
        ("Order", user("Order")),
        ("Element", bound("JSX.Element", "Element")),
        ("Date", library("Date")),
    ] {
        assert_eq!(
            compare(&name(declared), &found),
            C::Same,
            "{declared} vs {found:?}"
        );
        let written = Written {
            text: "",
            shape: Some(&found),
        };
        assert_eq!(
            compare_for(
                Dialect {
                    language: TypeScript,
                    names: &Names::default()
                },
                &name(declared),
                written
            ),
            C::Same
        );
    }
}

#[test]
fn a_qualified_order_needs_the_exact_package_or_definition() {
    let order = name("shop.Order");
    let imported = |package: &str| TypeShape::Named {
        text: "Models.Order".into(),
        binding: Binding::Imported {
            target: format!("{package}#Order"),
        },
    };
    let names = Names::default().with("shop.Order", Identity::Package("sales#Order".into()));
    assert_eq!(super::compare(&order, &imported("sales"), &names), C::Same);
    assert_eq!(
        super::compare_async_return(&order, &promise(imported("billing")), &names),
        C::Differ
    );
    let order_entity = archkeel_model::testing::symbol_entity("SYM-sales", "sales.Order", true);
    let names = Names::default().with("shop.Order", Identity::Definition(&order_entity));
    assert!(matches!(
        super::compare(&order, &bound("Models.Order", "Order"), &names),
        C::Unproven(_)
    ));
    let defined = |id: &str| TypeShape::Named {
        text: "Models.Order".into(),
        binding: Binding::Defined {
            target: "src/sales.ts#Order".into(),
            definition_id: Some(archkeel_facts::ids::FactId::new(id)),
        },
    };
    assert_eq!(
        super::compare(&order, &defined("SYM-sales"), &names),
        C::Same
    );
    assert_eq!(
        super::compare(&order, &defined("SYM-billing"), &names),
        C::Differ
    );
    let un_defined = archkeel_model::testing::symbol_entity("SYM-sales", "sales.Order", false);
    let un_names = Names::default().with("shop.Order", Identity::Definition(&un_defined));
    assert_eq!(
        super::compare(&order, &defined("SYM-sales"), &un_names),
        C::Differ
    );
    assert!(matches!(
        compare(&order, &imported("sales")),
        C::Unproven(_)
    ));
}

#[test]
fn a_name_is_the_symbol_that_the_compiler_bound_never_the_written_text() {
    // `import { Invoice as Order }`: the text says `Order`, the compiler binds `Invoice`.
    assert_eq!(
        compare(&name("Order"), &bound("Order", "Invoice")),
        C::Unmapped
    );
    // A type parameter or an unbound name that is spelled `Order` is no `Order`.
    assert_eq!(compare(&name("Order"), &unproven("Order")), C::Unmapped);
    assert_eq!(compare(&name("Order"), &user("Invoice")), C::Unmapped);
}

#[test]
fn a_written_type_without_a_tree_is_not_mapped() {
    let declared = name("text");
    assert_eq!(
        compare_for(
            Dialect {
                language: TypeScript,
                names: &Names::default()
            },
            &declared,
            Written::text("string")
        ),
        C::Unmapped
    );
}

#[test]
fn optional_unions_and_nested_nullish_map() {
    let opt = T::Optional(Box::new(name("text")));
    let string = prim("string");
    for found in [
        union(vec![string.clone(), nothing()]),
        union(vec![nothing(), string.clone(), nothing()]),
        union(vec![string.clone(), union(vec![nothing(), nothing()])]),
        union(vec![union(vec![string.clone(), nothing()]), nothing()]),
    ] {
        assert_eq!(compare(&opt, &found), C::Same, "{found:?}");
    }
    assert_eq!(compare(&opt, &string), C::Differ);
    assert_eq!(
        compare(&opt, &union(vec![string.clone(), prim("number")])),
        C::Differ
    );
    assert_eq!(
        compare(&opt, &union(vec![prim("number"), nothing()])),
        C::Differ
    );
    assert_eq!(
        compare(
            &opt,
            &union(vec![prim("number"), union(vec![nothing(), nothing()])])
        ),
        C::Differ
    );
    // `string | void` is no optional value: `void` is no nullish arm.
    assert_eq!(
        compare(&opt, &union(vec![string.clone(), prim("void")])),
        C::Differ
    );
    assert_eq!(
        compare(&opt, &union(vec![string.clone(), user("Alias")])),
        C::Unmapped
    );
    assert_eq!(
        compare(
            &opt,
            &union(vec![string.clone(), prim("number"), nothing()])
        ),
        C::Unmapped
    );
    assert_eq!(
        compare(&opt, &union(vec![nothing(), nothing()])),
        C::Unmapped
    );
    let order = T::Optional(Box::new(name("Order")));
    assert_eq!(
        compare(&order, &union(vec![user("Order"), nothing()])),
        C::Same
    );
    assert_eq!(compare(&order, &user("Order")), C::Unmapped);
}

#[test]
fn collections_maps_and_tuples_map() {
    let list = T::List(Box::new(name("text")));
    assert_eq!(compare(&list, &array(prim("string"))), C::Same);
    assert_eq!(
        compare(
            &T::List(Box::new(T::Optional(Box::new(name("text"))))),
            &array(union(vec![prim("string"), nothing()]))
        ),
        C::Same
    );
    assert_eq!(compare(&list, &array(prim("number"))), C::Differ);
    assert_eq!(compare(&list, &prim("string")), C::Differ);
    // A tuple has one type for each position: it is no list.
    assert_eq!(compare(&list, &tuple(vec![prim("string")])), C::Differ);

    let map = T::Map(Box::new(name("text")), Box::new(name("integer")));
    assert_eq!(
        compare(&map, &record(prim("string"), prim("number"))),
        C::Same
    );
    assert_eq!(
        compare(&map, &record(prim("number"), prim("string"))),
        C::Differ
    );

    let pair = T::Tuple(vec![name("text"), name("integer")]);
    assert_eq!(
        compare(&pair, &tuple(vec![prim("string"), prim("number")])),
        C::Same
    );
    assert_eq!(
        compare(
            &T::List(Box::new(pair.clone())),
            &array(tuple(vec![prim("string"), prim("number")]))
        ),
        C::Same
    );
    assert_eq!(compare(&pair, &tuple(vec![prim("string")])), C::Differ);
    assert_eq!(
        compare(&pair, &tuple(vec![prim("string"), prim("boolean")])),
        C::Differ
    );
    assert_eq!(compare(&pair, &array(prim("string"))), C::Differ);
    // An element that the collector does not represent (`number?`, `...number[]`) is not mapped.
    assert_eq!(
        compare(&pair, &tuple(vec![prim("string"), unproven("number?")])),
        C::Unmapped
    );
}

#[test]
fn conflicting_builtins_differ() {
    assert_eq!(compare(&name("text"), &prim("number")), C::Differ);
    assert_eq!(
        compare(&name("text"), &union(vec![prim("string"), nothing()])),
        C::Differ
    );
    assert_eq!(
        compare(&name("text"), &union(vec![prim("string"), prim("number")])),
        C::Differ
    );
    assert_eq!(compare(&name("text"), &promise(prim("string"))), C::Differ);
    assert_eq!(compare(&name("Order"), &prim("string")), C::Differ);
    assert_eq!(
        compare(&name("Order"), &union(vec![user("Order"), nothing()])),
        C::Differ
    );
    assert_eq!(compare(&name("Order"), &user("Invoice")), C::Unmapped);
    assert_eq!(
        compare(
            &T::Tuple(vec![name("text"), name("integer")]),
            &tuple(vec![dynamic("unknown"), prim("string")])
        ),
        C::Differ
    );
}

#[test]
fn async_promise_returns_unwrap_and_check() {
    let text = name("text");
    assert_eq!(
        compare_async_return(&text, &promise(prim("string"))),
        C::Same
    );
    assert_eq!(
        compare_async_return(&text, &promise(prim("number"))),
        C::Differ
    );
    assert_eq!(
        compare_async_return(
            &text,
            &union(vec![promise(prim("string")), promise(prim("number"))])
        ),
        C::Differ
    );
    assert_eq!(
        compare_async_return(&name("unit"), &promise(prim("void"))),
        C::Same
    );
    assert_eq!(
        compare_async_return(
            &T::List(Box::new(text.clone())),
            &promise(array(prim("string")))
        ),
        C::Same
    );
    assert_eq!(
        compare_async_return(
            &T::Optional(Box::new(name("Order"))),
            &promise(union(vec![user("Order"), nothing()]))
        ),
        C::Same
    );
    assert_eq!(compare_async_return(&text, &prim("string")), C::Differ);
    // A `Promise` that the compiler does not bind to the library type is no promise.
    let custom = TypeShape::Applied {
        text: "CustomPromise<string>".to_owned(),
        head: Box::new(user("CustomPromise")),
        args: vec![prim("string")],
    };
    assert_eq!(compare_async_return(&text, &custom), C::Unmapped);
    assert_eq!(
        compare_async_return(&text, &promise(dynamic("unknown"))),
        C::Unmapped
    );
}

#[test]
fn unknown_and_complex_ts_forms_stay_unmapped() {
    let applied_user = TypeShape::Applied {
        text: "Partial<Order>".to_owned(),
        head: Box::new(library("Partial")),
        args: vec![user("Order")],
    };
    for found in [
        dynamic("any"),
        dynamic("unknown"),
        prim("object"),
        prim("symbol"),
        prim("bigint"),
        applied_user,
        unproven("A & B"),
        unproven("(x: string) => number"),
        unproven("never"),
        TypeShape::Literal {
            text: "'admin'".to_owned(),
            plain: true,
        },
        union(vec![prim("string"), dynamic("any")]),
    ] {
        assert_eq!(compare(&name("text"), &found), C::Unmapped, "{found:?}");
    }
    assert_eq!(
        compare(
            &T::Result(Box::new(name("Order")), Box::new(name("Err"))),
            &user("Order")
        ),
        C::Unmapped
    );
}
