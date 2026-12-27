// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_facts::nullable::Nullable;
use archkeel_facts::type_shape::{Binding, Family, TypeShape};
use archkeel_facts::vocab::{InventoryStatus, MemberKind};
use archkeel_facts::SymbolFact;

use crate::collect::tests::run;

fn collect_lib(source: &str) -> crate::reply::Collected {
    let files = [
        ("crates/Cargo.toml", "[package]\nname = \"a\"\n"),
        ("crates/src/lib.rs", source),
    ];
    run(&files, true)
}

#[test]
fn complete_signatures_publish_the_written_structure_and_omitted_unit() {
    let facts = collect_lib(
        "use std::collections::{HashMap, BTreeSet};\n\
         pub fn f(a: Vec<u8>, b: &[u8], c: Option<&str>, d: HashMap<String, BTreeSet<u32>>) {}\n\
         pub fn g() -> Result<(bool, f64), ()> { todo!() }\n",
    );
    let function = |name| {
        facts
            .symbols
            .iter()
            .find_map(|r| match r.payload() {
                SymbolFact::Function(call) if call.name == name => Some(call),
                _ => None,
            })
            .unwrap()
    };
    let f = function("f");
    check_byte_sequences(&f.parameters[..2]);
    check_generics(&f.parameters[2..]);
    assert!(matches!(&f.returns_shape, Some(TypeShape::Primitive { name, .. }) if name == "unit"));
    assert!(
        matches!(&function("g").returns_shape, Some(TypeShape::Applied { args, .. })
        if matches!(&args[0], TypeShape::Collection { family: Family::Tuple, .. }))
    );
}

fn check_byte_sequences(parameters: &[archkeel_facts::nested::Parameter]) {
    for (parameter, expected) in parameters.iter().zip(["list", "slice"]) {
        assert!(
            matches!(&parameter.shape,
                Some(TypeShape::Collection { family: Family::Sequence, name, args, .. })
                if name == expected && matches!(args.as_slice(), [TypeShape::Primitive { name, .. }] if name == "byte")
            ),
            "{:?}",
            parameter.shape
        );
    }
}

fn check_generics(parameters: &[archkeel_facts::nested::Parameter]) {
    assert!(
        matches!(&parameters[0].shape, Some(TypeShape::Applied { args, .. })
        if matches!(args.as_slice(), [TypeShape::Primitive { name, .. }] if name == "text"))
    );
    assert!(
        matches!(&parameters[1].shape, Some(TypeShape::Collection { family: Family::Mapping, args, .. })
        if matches!(&args[1], TypeShape::Collection { name, .. } if name == "set"))
    );
}

#[test]
fn fields_and_constants_have_scalar_shapes() {
    let facts = collect_lib("pub struct Row { pub label: String }\npub const SIZE: usize = 1;\n");
    assert!(facts.symbols.iter().any(|r| matches!(r.payload(), SymbolFact::Class(row)
        if matches!(&row.attribute_declarations[0].shape, Some(TypeShape::Primitive { name, .. }) if name == "text"))));
    assert!(facts.symbols.iter().any(|r| matches!(r.payload(), SymbolFact::Constant(size)
        if matches!(&size.annotation_shape, Some(TypeShape::Primitive { name, .. }) if name == "integer"))));
}

#[test]
fn local_and_generic_names_cannot_prove_standard_types() {
    for source in [
        "pub fn f() -> Option<bool> { todo!() }\npub struct Option<T>(T);",
        "pub fn f() -> String { todo!() }\npub struct String;",
        "pub fn f<String>() -> String { todo!() }",
        "use custom::String;\npub fn f() -> String { todo!() }",
        "use custom::*;\npub fn f() -> String { todo!() }",
        "pub fn f() -> other::Option<bool> { todo!() }",
        "pub fn f() -> std::other::HashSet<bool> { todo!() }",
    ] {
        let facts = collect_lib(source);
        assert!(facts.symbols.iter().any(|r| matches!(r.payload(), SymbolFact::Function(call)
            if matches!(call.returns_shape, Some(TypeShape::Named { binding: Binding::Unproven { .. }, .. })))), "{source}");
    }
}

#[test]
fn enum_variants_and_carrying_fields_are_measured_with_complete_inventory() {
    let facts = collect_lib(
        "#[derive(Debug, Clone)]\n\
         pub enum Event {\n\
             Idle,\n\
             Tick(u64, String),\n\
             Move { x: i32, y: i32 },\n\
         }\n",
    );
    let class = facts
        .symbols
        .iter()
        .find_map(|r| match r.payload() {
            SymbolFact::Class(d) if d.name == "Event" => Some(d),
            _ => None,
        })
        .expect("Event class");
    assert_eq!(
        class.attribute_declarations[0].shape,
        Some(TypeShape::Nothing {})
    );
    assert!(
        matches!(&class.attribute_declarations[1].shape, Some(TypeShape::Collection { name, args, .. })
        if name == "tuple" && args.len() == 2)
    );
    assert!(
        matches!(&class.attribute_declarations[2].shape, Some(TypeShape::Collection { name, args, .. })
        if name == "record" && matches!(&args[0], TypeShape::Annotated { text, .. } if text == "x"))
    );
    assert_eq!(
        class.enum_members.as_deref(),
        Some(&["Idle".to_owned(), "Tick".to_owned(), "Move".to_owned()][..])
    );
    let attrs: Vec<(&str, Option<&str>, &str)> = class
        .attribute_declarations
        .iter()
        .map(|a| {
            (
                a.name.as_str(),
                a.annotation.as_deref(),
                a.visibility.kind.as_str(),
            )
        })
        .collect();
    assert_eq!(
        attrs,
        vec![
            ("Idle", None, "public"),
            ("Tick", Some("(u64, String)"), "public"),
            ("Move", Some("{ x: i32, y: i32 }"), "public"),
        ]
    );
    let attr_inv = class
        .member_inventories
        .iter()
        .find(|inv| inv.kind == MemberKind::Attribute)
        .expect("attribute inventory");
    assert_eq!(attr_inv.status, InventoryStatus::Complete);
    assert_eq!(attr_inv.definition_ids.len(), 3);
    let method_inv = class
        .member_inventories
        .iter()
        .find(|inv| inv.kind == MemberKind::Method)
        .expect("method inventory");
    assert_eq!(method_inv.status, InventoryStatus::Partial);
}

#[test]
fn enum_with_non_inert_variant_or_type_attr_stays_partial() {
    let facts = collect_lib(
        "#[custom_attr]\n\
         pub enum Gated {\n\
             A,\n\
             #[cfg(feature = \"extra\")]\n\
             B,\n\
         }\n\
         pub enum VariantAttr {\n\
             One,\n\
             #[custom_variant]\n\
             Two,\n\
         }\n",
    );
    for name in ["Gated", "VariantAttr"] {
        let class = facts
            .symbols
            .iter()
            .find_map(|r| match r.payload() {
                SymbolFact::Class(d) if d.name == name => Some(d),
                _ => None,
            })
            .expect(name);
        let attr_inv = class
            .member_inventories
            .iter()
            .find(|inv| inv.kind == MemberKind::Attribute)
            .expect("attribute inventory");
        assert_eq!(attr_inv.status, InventoryStatus::Partial, "{name}");
    }
}

#[test]
fn constants_record_type_annotation_unless_non_inert_attr_present() {
    let facts = collect_lib(
        "pub const LIMIT: usize = 64;\n\
         #[custom_const]\n\
         pub const REWRITTEN: usize = 1;\n\
         pub struct Holder;\n\
         impl Holder {\n\
             pub const TAG: &'static str = \"v1\";\n\
         }\n",
    );
    let find_const = |qualified: &str| {
        facts
            .symbols
            .iter()
            .find_map(|r| match r.payload() {
                SymbolFact::Constant(v) if v.qualified_name == qualified => Some(&v.annotation),
                _ => None,
            })
            .expect(qualified)
    };
    assert_eq!(
        find_const("ns.a.LIMIT"),
        &Nullable::Value("usize".to_owned())
    );
    assert_eq!(find_const("ns.a.REWRITTEN"), &Nullable::Absent);
    assert_eq!(
        find_const("ns.a.Holder.TAG"),
        &Nullable::Value("&'static str".to_owned())
    );
}
