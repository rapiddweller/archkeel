// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_contract::DeclaredType as T;
use archkeel_facts::type_shape::{Binding, Family, TypeShape, Unproven};

use crate::annotation_core::Compared as C;
use crate::type_names::{Identity, Names};

fn compare(declared: &T, found: &TypeShape) -> C {
    super::compare(declared, found, &Names::default())
}

// The builders write neutral primitive shapes mirroring TypeScript's collector output
// (plus `integer` where tests check declared/measured mismatch cases).

pub(super) fn prim(name: &str) -> TypeShape {
    TypeShape::Primitive {
        text: name.to_owned(),
        name: match name {
            "number" => "numeric",
            "string" => "text",
            "boolean" => "bool",
            "void" => "unit",
            other => other,
        }
        .to_owned(),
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
    sequence(Family::Sequence, "list", vec![element])
}

pub(super) fn tuple(items: Vec<TypeShape>) -> TypeShape {
    sequence(Family::Tuple, "tuple", items)
}

pub(super) fn record(key: TypeShape, value: TypeShape) -> TypeShape {
    TypeShape::Collection {
        text: "Record".to_owned(),
        family: Family::Mapping,
        name: "map".to_owned(),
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
        head: Box::new(library("future")),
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
        ("integer", prim("integer")),
        ("number", prim("number")),
        ("text", prim("string")),
        ("bytes", prim("bytes")),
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
    for path in ["sales.Order", "sales::Order", "sales#Order#Other", "#Order"] {
        let path_only = TypeShape::Named {
            text: "Order".into(),
            binding: Binding::Imported {
                target: path.into(),
            },
        };
        assert_eq!(super::compare(&order, &path_only, &names), C::Unmapped);
    }
    assert_eq!(super::compare(&order, &imported("sales"), &names), C::Same);
    assert_eq!(
        super::compare(&order, &imported("billing"), &names),
        C::Differ
    );
    let order_entity = archkeel_model::testing::symbol_entity("SYM-sales", "sales.Order", true);
    let names = Names::default().with("shop.Order", Identity::Definition(&order_entity));
    assert_eq!(
        super::compare(&order, &imported("sales"), &names),
        C::Unmapped
    );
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
    assert!(matches!(
        compare(&name("Order"), &unproven("Order")),
        C::Unproven(_)
    ));
    assert_eq!(compare(&name("Order"), &user("Invoice")), C::Unmapped);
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

    let map = T::Map(Box::new(name("text")), Box::new(name("number")));
    assert_eq!(
        compare(&map, &record(prim("string"), prim("number"))),
        C::Same
    );
    assert_eq!(
        compare(&map, &record(prim("number"), prim("string"))),
        C::Differ
    );

    let pair = T::Tuple(vec![name("text"), name("number")]);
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
fn numeric_does_not_satisfy_integer_across_shapes() {
    // A floating-point or general `numeric` value (e.g. TypeScript `number` holding 12.75)
    // must not satisfy an `integer` contract, whether direct, in a set, or nested.
    assert_eq!(compare(&name("integer"), &prim("number")), C::Differ);
    assert_eq!(compare(&name("number"), &prim("number")), C::Same);
    assert_eq!(compare(&name("integer"), &prim("integer")), C::Same);

    let set_num = sequence(Family::Sequence, "set", vec![prim("number")]);
    assert_eq!(
        compare(&T::Set(Box::new(name("integer"))), &set_num),
        C::Differ
    );
    assert_eq!(
        compare(&T::Set(Box::new(name("number"))), &set_num),
        C::Same
    );
    assert_eq!(
        compare(
            &T::Map(Box::new(name("text")), Box::new(name("integer"))),
            &record(prim("string"), prim("number"))
        ),
        C::Differ
    );
    assert_eq!(
        compare(
            &T::Tuple(vec![name("text"), name("integer")]),
            &tuple(vec![prim("string"), prim("number")])
        ),
        C::Differ
    );
    assert_eq!(
        compare(
            &T::Optional(Box::new(name("integer"))),
            &union(vec![prim("number"), nothing()])
        ),
        C::Differ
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
