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
    assert_eq!(
        facts.navigation_state,
        Some(archkeel_facts::envelope::CollectionState::Partial)
    );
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

#[test]
fn navigation_selects_the_hosts_atomic_implementations() {
    let files = [
        (
            "crates/Cargo.toml",
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
        ),
        (
            "crates/src/lib.rs",
            r#"
#[cfg(target_has_atomic = "ptr")]
use atomic as selected;
#[cfg(not(target_has_atomic = "ptr"))]
use fallback as selected;
#[cfg(target_has_atomic = "128")]
use atomic as wide;
#[cfg(not(target_has_atomic = "128"))]
use fallback as wide;
fn atomic() {}
fn fallback() {}
fn run() { selected(); wide(); }
"#,
        ),
    ];
    let code = index(&files, NO_SYSROOT);
    let calls = names(&code);
    assert_eq!(calls.len(), 2);
    for (name, available) in [
        ("selected", cfg!(target_has_atomic = "ptr")),
        ("wide", cfg!(target_has_atomic = "128")),
    ] {
        let expected = if available { "atomic" } else { "fallback" };
        assert!(
            calls.iter().any(|(site, target)| {
                site == name && target.rsplit('.').next() == Some(expected)
            }),
            "{calls:?}"
        );
    }
}

#[test]
fn trait_implementation_bodies_and_nested_closures_have_distinct_code_callers() {
    let source = r#"
trait Work { fn run(&self); }
struct A<T>(T); struct B;
fn helper() {}
impl<T> Work for A<T> { fn run(&self) { helper(); let outer = || { let inner = || helper(); inner(); }; outer(); } }
impl Work for B { fn run(&self) { helper(); } }
trait Other { fn run(&self); }
impl<T> Other for A<T> { fn run(&self) { helper(); } }
fn visit() {
    struct Inner;
    impl Work for Inner { fn run(&self) { helper(); } }
}
"#;
    let files = [
        (
            "crates/Cargo.toml",
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
        ),
        ("crates/src/lib.rs", source),
    ];
    let code = index(&files, NO_SYSROOT);
    let functions: std::collections::BTreeMap<_, _> = code
        .symbols
        .iter()
        .filter_map(|row| match row.payload() {
            SymbolFact::Function(data) | SymbolFact::Method(data) => Some((row.fact_id(), data)),
            _ => None,
        })
        .collect();
    let mut sites = Vec::new();
    for candidate in code.navigation.iter().filter(|c| c.expression == "helper") {
        assert_eq!(functions[&candidate.declaration_id].name, "helper");
        let call = code
            .calls
            .iter()
            .find(|r| r.fact_id() == &candidate.call_id)
            .unwrap();
        let mut body = match &call.payload().data().source_definition_id {
            Nullable::Value(caller) => functions.get(caller).copied(),
            Nullable::Null | Nullable::Absent => None,
        }
        .expect("helper call needs a caller");
        let mut depth = 0;
        while body.name.starts_with("<closure@") {
            depth += 1;
            assert!(depth <= 2);
            body = functions[body.lexical_parent_id.as_ref().unwrap()];
        }
        let line = code
            .evidence
            .iter()
            .find(|e| e.id == candidate.call_evidence)
            .unwrap()
            .line;
        let name = body.qualified_name.rsplit('.').nth(1).unwrap();
        sites.push((line, name, depth));
    }
    sites.sort();
    assert_eq!(
        sites,
        [
            (5, "<A<T> as Work>", 0),
            (5, "<A<T> as Work>", 2),
            (6, "<B as Work>", 0),
            (8, "<A<T> as Other>", 0),
            (11, "<Inner as Work>", 0),
        ]
    );
    let base = crate::collect::tests::run(&files, false);
    let implementations: Vec<_> = base
        .symbols
        .iter()
        .filter_map(|row| match row.payload() {
            SymbolFact::Method(method) if method.parent.is_none() => Some(method),
            _ => None,
        })
        .collect();
    assert_eq!(implementations.len(), 4);
    assert!(implementations.iter().all(|method| method.name == "run"));
}

#[test]
fn answered_sites_measure_attempts_even_without_targets() {
    use super::super::{query::Answer, Worked};
    use crate::builder::Builder;
    use archkeel_facts::envelope::CollectionState::{Complete, Partial};

    let facts = index(
        &[
            ("crates/Cargo.toml", BASE),
            ("crates/src/lib.rs", "fn demo() { first(); second(); }"),
        ],
        None,
    );
    assert_eq!(facts.navigation_state, None);
    assert_eq!(facts.calls.len(), 2);
    let mut builder = Builder::default();
    builder.calls.extend(facts.calls);
    for evidence in facts.evidence {
        builder
            .evidence
            .insert(evidence.id.as_str().to_owned(), evidence);
    }
    let unresolved = |site| Answer {
        site,
        local: Vec::new(),
        outside: 0,
    };
    let (sites, expected) = builder.written_call_index();
    assert_eq!((sites.len(), expected), (2, 2));
    let worked = |answers| {
        Ok(Worked {
            library: true,
            answers,
        })
    };
    let all = sites.keys().cloned().map(unresolved).collect();
    assert_eq!(builder.measure_navigation(worked(all)), Complete);
    assert!(builder.navigation.is_empty());
    let first = sites.keys().next().unwrap();
    let repeated = vec![unresolved(first.clone()), unresolved(first.clone())];
    assert_eq!(builder.measure_navigation(worked(repeated)), Partial);
    assert!(builder
        .navigation_limitations
        .iter()
        .any(|why| why.contains("did not examine 1")));
}

#[test]
fn an_empty_inventory_requires_a_successful_analyzer() {
    use super::super::Worked;
    use crate::builder::Builder;
    use archkeel_facts::envelope::CollectionState::{Complete, Partial};

    let mut builder = Builder::default();
    assert_eq!(
        builder.measure_navigation(Ok(Worked {
            library: true,
            answers: Vec::new()
        })),
        Complete
    );
    assert_eq!(
        builder.measure_navigation(Err("worker stopped".into())),
        Partial
    );
}

#[test]
fn ambiguous_call_locations_and_repeated_answers_never_choose_a_target() {
    use super::super::{query::Answer, Worked};
    use crate::builder::Builder;
    use archkeel_facts::envelope::CollectionState::{Complete, Partial};

    let facts = index(
        &[
            ("crates/Cargo.toml", BASE),
            (
                "crates/src/lib.rs",
                "fn target() {} fn demo() { target(); }",
            ),
        ],
        None,
    );
    let mut builder = Builder::default();
    builder.calls.extend(facts.calls);
    builder.symbols.extend(facts.symbols);
    for evidence in facts.evidence {
        builder
            .evidence
            .insert(evidence.id.as_str().to_owned(), evidence);
    }
    let (sites, expected) = builder.written_call_index();
    assert_eq!(expected, 1);
    let site = sites.into_keys().next().unwrap();
    let anchors = builder.definition_anchors();
    let &(file, line, column, name) = anchors.keys().find(|key| key.3 == "target").unwrap();
    let target = ((file.to_owned(), line, column), name.to_owned());
    drop(anchors);
    let answer = |linked| Answer {
        site: site.clone(),
        local: if linked {
            vec![target.clone()]
        } else {
            Vec::new()
        },
        outside: 0,
    };
    let worked = |answers| {
        Ok(Worked {
            library: true,
            answers,
        })
    };
    assert_eq!(
        builder.measure_navigation(worked(vec![answer(true)])),
        Complete
    );
    assert_eq!(builder.navigation.len(), 1);
    for first in [true, false] {
        builder.navigation_limitations.clear();
        let duplicate = vec![answer(first), answer(!first)];
        assert_eq!(builder.measure_navigation(worked(duplicate)), Partial);
        assert!(builder.navigation.is_empty());
        assert!(builder.navigation_limitations[0].contains("multiple answers for 1"));
    }
    for count in [2, 3] {
        builder.navigation_limitations.clear();
        builder.calls.push(builder.calls[0].clone());
        assert_eq!(
            builder.measure_navigation(worked(vec![answer(true)])),
            Partial
        );
        assert!(builder.navigation.is_empty());
        assert!(builder.navigation_limitations[0]
            .contains(&format!("cannot distinguish {count} written calls")));
    }
}
