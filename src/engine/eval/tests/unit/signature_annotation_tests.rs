// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::{annotation_of, shape::compare, Compared, Found, Names, TypeShape};
use archkeel_contract::DeclaredType as T;
use archkeel_facts::type_shape::{Binding, Family};

fn name(text: &str) -> T {
    T::Name(text.into())
}

fn primitive(name: &str) -> TypeShape {
    TypeShape::Primitive {
        text: "unfamiliar spelling".into(),
        name: name.into(),
    }
}

#[test]
fn a_seventh_collector_supplies_shapes_without_any_profile_selection() {
    let names = Names::default();
    let mut found = Found::default();
    let declared = name("integer");
    annotation_of(
        &names,
        "return",
        &declared,
        Some("unfamiliar spelling"),
        Some(&primitive("integer")),
        &mut found,
    );
    assert!(found.differences.is_empty() && found.unmeasured.is_empty());
    annotation_of(
        &names,
        "return",
        &declared,
        Some("unfamiliar spelling"),
        None,
        &mut found,
    );
    assert_eq!(found.unmeasured, ["annotation shape missing: return"]);
    annotation_of(
        &names,
        "return",
        &declared,
        Some("unfamiliar spelling"),
        Some(&primitive("text")),
        &mut found,
    );
    assert_eq!(found.differences[0].2, "unfamiliar spelling");
}

#[test]
fn findings_quote_the_written_annotation() {
    for (written, shape) in [
        ("null", TypeShape::Nothing {}),
        ("undefined", TypeShape::Nothing {}),
        ("None", TypeShape::Nothing {}),
        ("(bool)", primitive("bool")),
    ] {
        let mut found = Found::default();
        annotation_of(
            &Names::default(),
            "return",
            &name("integer"),
            Some(written),
            Some(&shape),
            &mut found,
        );
        assert_eq!(found.differences[0].2, written);
    }
}

#[test]
fn byte_sequences_keep_their_element_and_sets_are_distinct() {
    let names = Names::default();
    let sequence = |name: &str| TypeShape::Collection {
        family: Family::Sequence,
        text: "Vec<u8>".into(),
        name: name.into(),
        args: vec![primitive("byte")],
        open_end: false,
    };
    let bytes = sequence("list");
    assert_eq!(compare(&name("bytes"), &bytes, &names), Compared::Same);
    let list = T::List(Box::new(name("integer")));
    assert_eq!(compare(&list, &bytes, &names), Compared::Same);
    assert_eq!(compare(&list, &sequence("set"), &names), Compared::Differ);
    let set = T::Set(Box::new(name("integer")));
    assert_eq!(compare(&set, &sequence("set"), &names), Compared::Same);
    assert_eq!(compare(&set, &sequence("list"), &names), Compared::Differ);
    assert_eq!(
        compare(&set, &sequence("unknown"), &names),
        Compared::Unmapped
    );
}

#[test]
fn incomplete_element_evidence_cannot_prove_a_mismatch_or_an_empty_tuple() {
    let names = Names::default();
    let list = TypeShape::Collection {
        family: Family::Sequence,
        name: "list".into(),
        text: "Vec<T>".into(),
        args: vec![TypeShape::Unannotated {}],
        open_end: false,
    };
    assert_eq!(compare(&name("bytes"), &list, &names), Compared::Unmapped);
    let tuple = TypeShape::Collection {
        family: Family::Tuple,
        name: "tuple".into(),
        text: "tuple".into(),
        args: vec![],
        open_end: true,
    };
    assert_eq!(
        compare(&T::Tuple(vec![]), &tuple, &names),
        Compared::Unmapped
    );
}

#[test]
fn a_proven_result_checks_both_channels() {
    let result = TypeShape::Applied {
        text: "outcome".into(),
        head: Box::new(TypeShape::Named {
            text: "outcome".into(),
            binding: Binding::Builtin {
                target: "result".into(),
            },
        }),
        args: vec![primitive("bool"), primitive("text")],
    };
    for (error, expected) in [("text", Compared::Same), ("integer", Compared::Differ)] {
        let declared = T::Result(Box::new(name("bool")), Box::new(name(error)));
        assert_eq!(compare(&declared, &result, &Names::default()), expected);
    }
}

#[test]
fn a_nullable_text_differs_from_required_text() {
    let found = TypeShape::Union {
        text: "str | None".into(),
        arms: vec![primitive("text"), TypeShape::Nothing {}],
    };
    assert_eq!(
        compare(&name("text"), &found, &Names::default()),
        Compared::Differ
    );
    let optional = T::Optional(Box::new(name("text")));
    assert_eq!(
        compare(&optional, &found, &Names::default()),
        Compared::Same
    );
    let ambiguous = TypeShape::Union {
        text: "str | int | None".into(),
        arms: vec![found, primitive("integer")],
    };
    assert_eq!(
        compare(&optional, &ambiguous, &Names::default()),
        Compared::Unmapped
    );
}
