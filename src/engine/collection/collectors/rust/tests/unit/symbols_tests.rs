// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_facts::data::{CallableData, ValueData};
use archkeel_facts::SymbolFact;

use crate::collect::tests::run;
use crate::reply::Collected;

/// `kind qualified visibility` of each symbol record, sorted. The crate `a` has the module `ns.a`.
fn rows(source: &str, exclude_tests: bool) -> Vec<String> {
    let files = [
        ("crates/Cargo.toml", "[package]\nname = \"a\"\n"),
        ("crates/src/lib.rs", source),
    ];
    let facts = run(&files, exclude_tests);
    list(&facts)
}

fn value(kind: &str, data: &ValueData) -> String {
    let vis = &data.visibility_detail.kind;
    format!("{kind} {} {vis}", data.qualified_name)
}

fn callable(kind: &str, data: &CallableData) -> String {
    let vis = &data.visibility_detail.kind;
    format!("{kind} {} {vis}", data.qualified_name)
}

fn list(facts: &Collected) -> Vec<String> {
    let mut found: Vec<String> = facts
        .symbols
        .iter()
        .map(|record| match record.payload() {
            SymbolFact::Class(data) => {
                let vis = &data.visibility_detail.kind;
                format!("class {} {vis}", data.qualified_name)
            }
            SymbolFact::Function(data) => callable("function", data),
            SymbolFact::Method(data) => callable("method", data),
            SymbolFact::Constant(data) => value("constant", data),
            SymbolFact::StaticConstant(data) => value("static", data),
            SymbolFact::TypeAlias(data) => value("alias", data),
            SymbolFact::Macro(data) => value("macro", data),
            other => format!("unexpected {other:?}"),
        })
        .collect();
    found.sort();
    found
}

#[test]
fn gated_scopes_keep_the_source_without_proving_the_signature() {
    let files = [
        ("crates/Cargo.toml", "[package]\nname = \"a\"\n"),
        (
            "crates/src/lib.rs",
            r#"
#![no_std]
#[cfg(any())] mod child;
mod file;
#[link(name = "c")] extern "C" { #[link_name = "abs"] fn linked(x: i32) -> i32; }
#[cfg(any())] mod inline { pub fn nested() {} }
#[cfg(any())] extern "C" { fn foreign(); }
#[cfg(any())] pub trait T { fn method(&self); }
#[cfg(any())] pub fn disabled() {}
pub fn live() {}
"#,
        ),
        ("crates/src/child.rs", "pub fn separate() {}\n"),
        ("crates/src/file.rs", "#![cfg(any())]\npub fn inner() {}\n"),
    ];
    let facts = run(&files, false);
    let mut signatures = Vec::new();
    for record in &facts.symbols {
        if let SymbolFact::Function(call) | SymbolFact::Method(call) = record.payload() {
            assert!(!record.evidence_ids.is_empty());
            signatures.push((call.name.as_str(), call.signature_complete));
        }
    }
    signatures.sort();
    assert_eq!(
        signatures,
        [
            ("disabled", Some(false)),
            ("foreign", Some(false)),
            ("inner", Some(false)),
            ("linked", Some(true)),
            ("live", Some(true)),
            ("method", Some(false)),
            ("nested", Some(false)),
            ("separate", Some(false)),
        ]
    );
}

#[test]
fn each_form_of_item_is_a_definition_with_its_visibility() {
    let source = "pub fn a() {}\nfn b() {}\npub(crate) struct C;\npub(super) enum D { X, Y }\n\
        pub(in crate::m) trait E {}\nconst F: u8 = 1;\npub static G: u8 = 2;\ntype H = u8;\n\
        pub union U { x: u8 }\npub(self) fn s() {}\n";
    assert_eq!(
        rows(source, false),
        [
            "alias ns.a.H private",
            "class ns.a.C package",
            "class ns.a.D package",
            "class ns.a.E package",
            "class ns.a.U public",
            "constant ns.a.F private",
            "function ns.a.a public",
            "function ns.a.b private",
            "function ns.a.s private",
            "static ns.a.G public",
        ]
    );
}

#[test]
fn the_spelling_of_a_restricted_visibility_is_kept() {
    let files = [
        ("crates/Cargo.toml", "[package]\nname = \"a\"\n"),
        (
            "crates/src/lib.rs",
            "pub(in crate::m) fn f() {}\npub(crate) fn g() {}",
        ),
    ];
    let facts = run(&files, false);
    let mut spellings: Vec<&str> = facts
        .symbols
        .iter()
        .filter_map(|record| match record.payload() {
            SymbolFact::Function(data) => Some(data.visibility_detail.spelling.as_str()),
            _ => None,
        })
        .collect();
    spellings.sort_unstable();
    assert_eq!(spellings, ["pub(crate)", "pub(in crate::m)"]);
}

#[test]
fn an_inherent_impl_binds_its_methods_and_a_trait_impl_keeps_the_written_name() {
    let source = "pub struct T;\nimpl T {\n pub fn make() -> T { T }\n fn get(&self) {}\n}\n\
        impl Clone for T { fn clone(&self) -> T { T } }\npub trait R { fn need(&self); fn all() {} }\n";
    assert_eq!(
        rows(source, false),
        [
            "class ns.a.R public",
            "class ns.a.T public",
            "method ns.a.<T as Clone>.clone private",
            "method ns.a.R.all public",
            "method ns.a.R.need public",
            "method ns.a.T.get private",
            "method ns.a.T.make public",
        ]
    );
}

#[test]
fn a_separate_impl_file_declares_a_method_without_binding_its_type() {
    let facts = run(
        &[
            ("crates/Cargo.toml", "[package]\nname = \"a\"\n"),
            ("crates/src/lib.rs", "pub mod http;\npub mod model;"),
            ("crates/src/model.rs", "pub struct Client;"),
            (
                "crates/src/http.rs",
                "impl crate::model::Client { pub fn send(&self) {} }",
            ),
        ],
        false,
    );
    let method = facts
        .symbols
        .iter()
        .find_map(|record| match record.payload() {
            SymbolFact::Method(method) if method.name == "send" => Some(method),
            _ => None,
        })
        .expect("written method declaration");
    assert_eq!(method.module.as_str(), "ns.a.http");
    assert_eq!(method.lexical_parent_id, None);
    assert_eq!(method.source_binding_unique, Some(false));
    assert_eq!(method.signature_complete, Some(false));
}

#[test]
fn a_method_has_its_type_as_parent_and_the_type_lists_it() {
    let source = "pub struct T;\nimpl T { pub fn make() {} pub fn get(&self) {} }\n";
    let files = [
        ("crates/Cargo.toml", "[package]\nname = \"a\"\n"),
        ("crates/src/lib.rs", source),
    ];
    let facts = run(&files, false);
    let ids: std::collections::BTreeMap<&str, &str> = facts
        .symbols
        .iter()
        .map(|record| (record.title.as_str(), record.fact_id().as_str()))
        .collect();
    let holder = ids["ns.a.T declaration"];
    let mut kinds = Vec::new();
    for record in &facts.symbols {
        if let SymbolFact::Method(data) = record.payload() {
            let parent = data.lexical_parent_id.as_ref().map(|id| id.as_str());
            assert_eq!(parent, Some(holder));
            assert_eq!(data.parent.as_deref(), Some("ns.a.T"));
            kinds.push(format!("{:?}", data.method_kind));
        }
        if let SymbolFact::Class(data) = record.payload() {
            let methods = &data.member_inventories[1];
            assert_eq!(methods.definition_ids.len(), 2);
            assert_eq!(
                methods.status,
                archkeel_facts::vocab::InventoryStatus::Partial
            );
        }
    }
    kinds.sort();
    assert_eq!(kinds, ["Some(Instance)", "Some(Static)"]);
}

#[test]
fn unbound_impls_keep_the_written_method_names() {
    let source = "impl Vec<u8> { fn a(&self) {} }\nimpl other::Type { fn b() {} }\n\
        impl<T> Missing<T> { fn c() {} }\nimpl &str { fn d() {} }\n";
    assert_eq!(
        rows(source, false),
        [
            "method ns.a.impl.&str.d private",
            "method ns.a.impl.Missing<T>.c private",
            "method ns.a.impl.Vec<u8>.a private",
            "method ns.a.impl.other::Type.b private",
        ]
    );
}

#[test]
fn an_item_in_a_block_is_no_definition_of_the_module() {
    let source = "pub fn run() {\n fn inner() {}\n struct Local;\n impl Local { fn m() {} }\n}\n";
    assert_eq!(rows(source, false), ["function ns.a.run public"]);
}

#[test]
fn an_item_that_a_macro_generates_is_not_invented() {
    let source = "make! { pub struct Generated; }\nmacro_rules! make { ($t:item) => { $t }; }\n\
        #[macro_export]\nmacro_rules! shown { () => {}; }\npub struct Real;\n\
        impl Real { make_method!(); pub fn plain() {} }\n";
    assert_eq!(
        rows(source, false),
        // AD-718 (#1450): the call tokens hold `pub struct Generated`, which `$t` writes.
        [
            "class ns.a.Generated public",
            "class ns.a.Real public",
            "macro ns.a.make package",
            "macro ns.a.shown public",
            "method ns.a.Real.plain public",
        ]
    );
}

#[test]
fn a_test_function_is_a_definition_only_when_the_request_keeps_tests() {
    let source = "pub fn real() {}\n#[cfg(test)]\nfn only_test() {}\n#[test]\nfn a_test() {}\n\
        #[cfg(test)]\nmod tests { pub fn helper() {} }\n";
    assert_eq!(
        rows(source, true),
        ["function ns.a.real public"],
        "the request excludes tests"
    );
    let kept = rows(source, false);
    assert!(!kept.contains(&"function ns.a.only_test private".to_owned()));
    assert!(kept.contains(&"function ns.a.a_test private".to_owned()));
}

#[test]
fn an_inline_module_names_its_items_and_scopes_the_impls() {
    let source = "pub mod m {\n pub struct S;\n impl S { pub fn f(&self) {} }\n}\n\
        pub struct S;\nimpl S { fn g() {} }\n";
    assert_eq!(
        rows(source, false),
        [
            "class ns.a.S public",
            "class ns.a.m.S public",
            "method ns.a.S.g private",
            "method ns.a.m.S.f public",
        ]
    );
}

#[test]
fn a_name_that_two_items_share_is_not_unique() {
    let source = "#[cfg(unix)]\nfn f() {}\n#[cfg(not(unix))]\nfn f() {}\nfn g() {}\n";
    let files = [
        ("crates/Cargo.toml", "[package]\nname = \"a\"\n"),
        ("crates/src/lib.rs", source),
    ];
    let facts = run(&files, false);
    let unique: Vec<(String, bool)> = facts
        .symbols
        .iter()
        .filter_map(|record| match record.payload() {
            SymbolFact::Function(data) => Some((
                data.name.clone(),
                data.source_binding_unique.unwrap_or(false),
            )),
            _ => None,
        })
        .collect();
    assert!(unique.contains(&("g".to_owned(), true)));
    assert_eq!(
        unique
            .iter()
            .filter(|(name, one)| name == "f" && !one)
            .count(),
        2
    );
}

#[test]
fn a_definition_gives_no_gap_and_cites_its_name() {
    let files = [
        ("crates/Cargo.toml", "[package]\nname = \"a\"\n"),
        ("crates/src/lib.rs", "m! {}\npub fn named() {}\n"),
    ];
    let facts = run(&files, false);
    // The definition gives no gap; the call of a macro that the scan does not read does (#1371).
    let reasons: Vec<_> = facts.gaps.iter().map(|gap| gap.title.as_str()).collect();
    assert_eq!(
        reasons,
        ["The macro m! is no macro_rules! of the workspace: the scan does not read its expansion"]
    );
    let record = &facts.symbols[0];
    let cited = facts
        .evidence
        .iter()
        .find(|e| e.id.as_str() == record.evidence_ids[0].as_str());
    assert_eq!(
        cited.map(|e| (e.line, e.excerpt.as_str())),
        Some((2, "pub fn named() {}"))
    );
}

#[test]
fn module_files_and_edges_use_the_package_of_their_rust_module() {
    let facts = run(
        &[
            ("crates/Cargo.toml", "[package]\nname = \"app\"\n"),
            ("crates/src/lib.rs", "mod folder; mod flat; fn root() {}"),
            (
                "crates/src/folder/mod.rs",
                "mod leaf; pub fn f() { leaf::f(); }",
            ),
            ("crates/src/folder/leaf.rs", "pub fn f() { crate::root(); }"),
            (
                "crates/src/flat.rs",
                "mod child; pub fn f() { child::f(); }",
            ),
            ("crates/src/flat/child.rs", "pub fn f() {}"),
        ],
        false,
    );
    let files: Vec<_> = facts
        .head
        .files
        .iter()
        .filter(|f| !f.rel_path.ends_with("Cargo.toml"))
        .map(|f| (f.module.as_str(), f.package.as_str()))
        .collect();
    assert_eq!(
        files,
        [
            ("ns.app.flat", "ns.app.flat"),
            ("ns.app.flat.child", "ns.app.flat"),
            ("ns.app.folder.leaf", "ns.app.folder"),
            ("ns.app.folder", "ns.app.folder"),
            ("ns.app", "ns.app"),
        ]
    );
    for import in &facts.imports {
        let data = import.payload().data();
        for (module, package) in [
            (data.source_module.as_str(), data.source_package.as_str()),
            (data.target_module.as_str(), data.target_package.as_str()),
        ] {
            if let Some(file) = facts
                .head
                .files
                .iter()
                .find(|f| f.module.as_str() == module)
            {
                assert_eq!(package, file.package.as_str(), "{module}");
            }
        }
    }
    for symbol in &facts.symbols {
        if let archkeel_facts::SymbolFact::Function(data) = symbol.payload() {
            let file = facts
                .head
                .files
                .iter()
                .find(|f| f.module == data.module)
                .unwrap();
            assert_eq!(data.package, file.package);
        }
    }
}

#[test]
fn an_excluded_test_child_does_not_make_a_production_package() {
    let facts = run(
        &[
            ("crates/Cargo.toml", "[package]\nname = \"app\"\n"),
            ("crates/src/lib.rs", "mod flat;"),
            ("crates/src/flat.rs", "#[cfg(test)] mod tests;"),
            ("crates/src/flat/tests.rs", ""),
        ],
        true,
    );
    let file = facts
        .head
        .files
        .iter()
        .find(|f| f.module.as_str() == "ns.app.flat")
        .unwrap();
    assert_eq!(file.package.as_str(), "ns.app");
}

#[test]
fn struct_named_fields_and_receiver_parameters_are_measured() {
    use archkeel_facts::nullable::Nullable;
    use archkeel_facts::vocab::{InventoryStatus, MemberKind};

    let source = "\
pub struct Order {
    pub id: u64,
    pub(crate) label: String,
    secret: Vec<u8>,
}
impl Order {
    pub fn total(&self, scale: i64) -> i64 { scale }
    pub fn empty() -> Order { Order { id: 0, label: String::new(), secret: Vec::new() } }
}
pub struct Pair(pub i32, i32);
";
    let facts = run(
        &[
            ("crates/Cargo.toml", "[package]\nname = \"a\"\n"),
            ("crates/src/lib.rs", source),
        ],
        false,
    );
    let order = facts
        .symbols
        .iter()
        .find_map(|r| match r.payload() {
            SymbolFact::Class(c) if c.name == "Order" => Some(c),
            _ => None,
        })
        .expect("Order class");
    let got: Vec<(&str, &str, Option<&str>)> = order
        .attribute_declarations
        .iter()
        .map(|a| {
            (
                a.name.as_str(),
                a.visibility.kind.as_str(),
                a.annotation.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            ("id", "public", Some("u64")),
            ("label", "package", Some("String")),
            ("secret", "private", Some("Vec<u8>")),
        ]
    );
    let attrs_inv = order
        .member_inventories
        .iter()
        .find(|i| i.kind == MemberKind::Attribute)
        .expect("attribute inventory");
    assert_eq!(attrs_inv.status, InventoryStatus::Complete);
    assert_eq!(attrs_inv.definition_ids.len(), 3);

    let pair = facts
        .symbols
        .iter()
        .find_map(|r| match r.payload() {
            SymbolFact::Class(c) if c.name == "Pair" => Some(c),
            _ => None,
        })
        .expect("Pair tuple struct");
    let pair_inv = pair
        .member_inventories
        .iter()
        .find(|i| i.kind == MemberKind::Attribute)
        .expect("pair attr inv");
    assert_eq!(pair_inv.status, InventoryStatus::Partial);

    for r in &facts.symbols {
        if let SymbolFact::Method(m) = r.payload() {
            if m.name == "total" {
                assert_eq!(m.receiver_parameter, Nullable::Value("self".to_owned()));
            } else if m.name == "empty" {
                assert_eq!(m.receiver_parameter, Nullable::Absent);
            }
        }
    }
}
