// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_facts::nullable::Nullable;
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
