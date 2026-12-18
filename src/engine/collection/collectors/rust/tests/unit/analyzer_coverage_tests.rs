// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_facts::nullable::Nullable;
use archkeel_facts::{CommonData, SymbolFact};
use archkeel_source::test_tree::Tree;

use super::{files, index, index_after_walk, names, reason, BASE, NO_SYSROOT};

#[test]
fn navigation_uses_the_text_that_the_walk_scanned() {
    let facts = index_after_walk(Tree::new(&files()), NO_SYSROOT, |root| {
        std::fs::write(root.join("crates/base/src/lib.rs"), [0xff]).unwrap();
    });
    assert!(names(&facts).iter().any(|(call, _)| call == "helper"));
}

#[test]
fn unreadable_source_limits_navigation() {
    let root = Tree::new(&files());
    std::fs::write(
        std::path::Path::new(&root.path()).join("crates/app/src/local.rs"),
        [0xff],
    )
    .unwrap();
    let facts = index_after_walk(root, NO_SYSROOT, |_| {});
    assert!(facts
        .navigation_limitations
        .iter()
        .any(|why| why == "File is not valid UTF-8: crates/app/src/local.rs"));
}

#[test]
fn an_unexamined_callee_limits_navigation() {
    let tree = [
        ("crates/Cargo.toml", BASE),
        (
            "crates/src/lib.rs",
            "fn helper() {}\nfn f() { (helper)(); }\n",
        ),
    ];
    let facts = index(&tree, NO_SYSROOT);
    assert!(facts
        .navigation_limitations
        .iter()
        .any(|why| why.contains("crates/src/lib.rs:2")));
    assert!(names(&facts).is_empty());
}

#[test]
fn nested_calls_do_not_borrow_the_outer_caller() {
    let text = "fn helper() {}\nfn outer() { let _ = || || helper();\n\
        let _ = async { helper(); }; fn local() { helper(); } }\n\
        pub struct T;\nimpl T { fn run(&self) { helper(); trait Inner { fn nested(); } helper(); } }\n\
        trait Action { fn act(&self) { helper(); struct U; impl U { fn nested() {} } helper(); } }\n";
    let facts = index(
        &[("crates/Cargo.toml", BASE), ("crates/src/lib.rs", text)],
        None,
    );
    let mut owners = Vec::new();
    for row in &facts.calls {
        let Nullable::Value(id) = &row.payload().data().source_definition_id else {
            continue;
        };
        let mut chain = Vec::new();
        let mut next = Some(id);
        while let Some(id) = next {
            let symbol = facts.symbols.iter().find(|s| s.fact_id() == id).unwrap();
            let (name, parent) = match symbol.payload() {
                SymbolFact::Function(f) => (f.name.as_str(), f.lexical_parent_id.as_ref()),
                SymbolFact::Method(m) => (m.name.as_str(), None),
                _ => ("unexpected caller", None),
            };
            chain.push(name);
            assert!(chain.len() <= 3);
            next = parent;
        }
        owners.push(chain.join("/"));
    }
    owners.sort_unstable();
    assert_eq!(facts.calls.len(), 7);
    let nested = "<closure@2:24>/<closure@2:21>/outer";
    assert_eq!(owners, [nested, "act", "act", "run", "run"]);
}

#[test]
fn an_included_module_can_shadow_a_dependency() {
    let mut tree = files();
    tree.retain(|(path, _)| *path != "crates/app/src/main.rs");
    tree.extend([
        (
            "crates/app/src/main.rs",
            "#[rustc_builtin_macro] macro_rules! include { ($file:expr) => {} }\n\
             include!(\"items.inc\");\nfn main() { base::helper(); }\n",
        ),
        (
            "crates/app/src/items.inc",
            "mod base { pub fn helper() {} }\n",
        ),
    ]);
    let facts = index(&tree, NO_SYSROOT);
    assert!(!names(&facts).iter().any(|(call, _)| call == "base::helper"));
    assert!(reason(&facts, "base::helper")
        .iter()
        .any(|why| why.contains("definition is not one scanned function")));
    tree.retain(|(path, _)| *path != "crates/app/src/main.rs");
    tree.push((
        "crates/app/src/main.rs",
        "include!(\"items.inc\"); fn main() { base::helper(); }",
    ));
    let missing = index(&tree, NO_SYSROOT);
    assert!(missing.navigation.is_empty());
    assert!(missing
        .navigation_limitations
        .iter()
        .any(|why| why.contains("Cannot expand include!")));
}

#[test]
fn a_nonliteral_include_limits_navigation() {
    let mut tree = files();
    tree.retain(|(path, _)| *path != "crates/app/src/main.rs");
    tree.push((
        "crates/app/src/main.rs",
        "include!(concat!(env!(\"OUT_DIR\"), \"/items.inc\"));\nfn main() { base::helper(); }\n",
    ));
    let facts = index(&tree, NO_SYSROOT);
    assert!(facts.navigation.is_empty());
    assert!(facts
        .navigation_limitations
        .iter()
        .any(|why| why.contains("Cannot locate include! in crates/app/src/main.rs")));
}
