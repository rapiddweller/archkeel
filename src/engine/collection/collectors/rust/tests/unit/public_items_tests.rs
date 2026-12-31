// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: `unused_public` judges each public module-level item that the collector states (#1450,
// AD-718). Each construct below either gives a record, a record whose name is not read (basis
// `macro_call`), or a gap with its place.

use archkeel_facts::nested::VisibilityDetail;
use archkeel_facts::SymbolFact;

use crate::collect::tests::run;
use crate::reply::Collected;

fn facts(source: &str) -> Collected {
    let files = [
        ("crates/Cargo.toml", "[package]\nname = \"a\"\n"),
        ("crates/src/lib.rs", source),
    ];
    run(&files, false)
}

/// `kind name visibility basis` of each public module-level record, sorted.
fn public(source: &str) -> Vec<String> {
    let row = |kind: &str, name: &str, parent: &Option<String>, v: &VisibilityDetail| {
        (parent.is_none() && v.kind == "public").then(|| format!("{kind} {name} {}", v.basis))
    };
    let mut found: Vec<String> = facts(source)
        .symbols
        .iter()
        .filter_map(|record| match record.payload() {
            SymbolFact::Class(d) => row("class", &d.name, &d.parent, &d.visibility_detail),
            SymbolFact::Function(d) => row("function", &d.name, &d.parent, &d.visibility_detail),
            SymbolFact::Constant(d) => row("constant", &d.name, &d.parent, &d.visibility_detail),
            SymbolFact::StaticConstant(d) => {
                row("static", &d.name, &d.parent, &d.visibility_detail)
            }
            SymbolFact::TypeAlias(d) => row("alias", &d.name, &d.parent, &d.visibility_detail),
            SymbolFact::Macro(d) => row("macro", &d.name, &d.parent, &d.visibility_detail),
            SymbolFact::DynamicBinding(d) => row("any", &d.name, &d.parent, &d.visibility_detail),
            _ => None,
        })
        .collect();
    found.sort();
    found
}

#[test]
fn the_functions_and_statics_of_an_extern_block_are_items() {
    let source =
        "extern \"C\" {\n    pub fn ext();\n    pub static EXT: u8;\n    fn hidden();\n}\n";
    assert_eq!(
        public(source),
        ["function ext declared", "static EXT declared"]
    );
}

#[test]
fn a_macro_that_writes_pub_gives_one_record_without_a_name_for_each_call() {
    let literal = "macro_rules! mk {\n    () => {\n        pub fn made() {}\n        pub const C: u8 = 1;\n    };\n}\nmk!();\n";
    assert_eq!(public(literal), ["any $item macro_call"]);
    let named =
        "macro_rules! mk {\n    ($n:ident) => {\n        pub fn $n() {}\n    };\n}\nmk!(made);\n";
    assert_eq!(public(named), ["any $item macro_call"]);
    let module = "macro_rules! mk {\n    () => {\n        pub mod inner {\n            pub fn f() {}\n        }\n        #[macro_export]\n        macro_rules! made {\n            () => {};\n        }\n    };\n}\nmk!();\n";
    assert_eq!(public(module), ["any $item macro_call"]);
    let private = "macro_rules! mk {\n    () => {\n        mod inner {\n            pub fn f() {}\n        }\n    };\n}\nmk!();\n";
    assert_eq!(public(private), ["any $item macro_call"]);
}

#[test]
fn a_visibility_that_the_call_gives_keeps_the_record() {
    let rules = "macro_rules! mk {\n    ($v:vis) => {\n        $v fn made() {}\n    };\n}\n";
    // The scan does not match the arms: each `pub` in the call tokens keeps the record.
    for call in ["mk!(pub(crate));", "mk!(pub);"] {
        assert_eq!(
            public(&format!("{rules}{call}\n")),
            ["any $item macro_call"]
        );
    }
    assert_eq!(public(&format!("{rules}mk!();\n")), Vec::<String>::new());
}

#[test]
fn an_item_that_the_scan_cannot_parse_is_a_gap_with_its_place() {
    let found = facts("pub macro made() {}\npub fn kept() {}\n");
    let gaps: Vec<&str> = found.gaps.iter().map(|gap| gap.title.as_str()).collect();
    assert_eq!(
        gaps,
        ["An item that the scan cannot parse may declare a public symbol"]
    );
}
