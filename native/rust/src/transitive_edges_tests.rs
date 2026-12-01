// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: the core passes a rule over a pair gap only when no gap reaches its target side
// (AD-418). A value can reach a caller from a crate that the caller reaches only through another
// crate (`app -> mid -> leaf`); a method call on it can reach a foreign member of `leaf`.
// Review B2 of #1121: each form names its candidate, or the test pins the named limit.

use archkeel_facts::GapFact;

use crate::collect::tests::run;

const LEAF_TYPE: &str = "pub struct S;\nimpl S {\n    pub fn own(&self) -> u8 {\n        3\n    }\n}\npub trait Tr {\n    fn t(&self) -> u8;\n}\nmod b;\nmod t;\n";
const LEAF_IMPL: &str = "impl crate::S {\n    pub fn m(&self) -> u8 {\n        1\n    }\n}\n";
/// The trait impl is in its own module `t`: an orphan impl, as `b` is the home of the method.
const LEAF_TRAIT_IMPL: &str =
    "impl crate::Tr for crate::S {\n    fn t(&self) -> u8 {\n        2\n    }\n}\n";

const ORPHAN: &str = "defines neither its trait nor its type";

/// The method-call pair gaps of `app -> mid -> leaf`, where `mid` is `mid_lib` and `app.a` is `a`.
/// `LEAF_TRAIT_IMPL` is an impl in a separate module.
fn pairs(mid_lib: &str, a: &str) -> Vec<(String, String)> {
    gaps(mid_lib, a, false)
}

/// The pair gaps of the orphan-module impl of `leaf.t`.
fn orphans(mid_lib: &str, a: &str) -> Vec<(String, String)> {
    gaps(mid_lib, a, true)
}

fn gaps(mid_lib: &str, a: &str, orphan: bool) -> Vec<(String, String)> {
    let files = [
        (
            "crates/Cargo.toml",
            "[workspace]\nmembers = [\"leaf\", \"mid\", \"app\"]\n",
        ),
        (
            "crates/leaf/Cargo.toml",
            "[package]\nname = \"leaf\"\nedition = \"2021\"\n",
        ),
        ("crates/leaf/src/lib.rs", LEAF_TYPE),
        ("crates/leaf/src/b.rs", LEAF_IMPL),
        ("crates/leaf/src/t.rs", LEAF_TRAIT_IMPL),
        (
            "crates/mid/Cargo.toml",
            "[package]\nname = \"mid\"\nedition = \"2021\"\n\
             [dependencies]\nleaf = { path = \"../leaf\" }\n",
        ),
        ("crates/mid/src/lib.rs", mid_lib),
        (
            "crates/app/Cargo.toml",
            "[package]\nname = \"app\"\nedition = \"2021\"\n\
             [dependencies]\nmid = { path = \"../mid\" }\n",
        ),
        ("crates/app/src/lib.rs", "mod a;\n"),
        ("crates/app/src/a.rs", a),
    ];
    let facts = run(&files, false);
    let mut found: Vec<(String, String)> = (facts.gaps.iter())
        .filter_map(|gap| match &gap.data {
            GapFact::CollectionGap(d)
                if d.reason.as_deref().is_some_and(|r| r.contains(ORPHAN)) == orphan =>
            {
                Some((
                    d.source_module.as_ref()?.as_str().to_owned(),
                    d.module.as_ref()?.as_str().to_owned(),
                ))
            }
            _ => None,
        })
        .collect();
    found.sort();
    found
}

fn leaf() -> Vec<(String, String)> {
    vec![("ns.app.a".to_owned(), "ns.leaf.b".to_owned())]
}

#[test]
fn a_method_call_on_a_value_that_a_dependency_returns_names_the_member_of_its_dependency() {
    let found = pairs(
        "pub fn get() -> leaf::S {\n    leaf::S\n}\n",
        "pub fn f() -> u8 {\n    mid::get().m()\n}\n",
    );
    assert_eq!(found, leaf());
}

#[test]
fn a_shadowed_receiver_of_a_reexported_type_keeps_the_member_gap() {
    let found = pairs(
        "pub use leaf::S;\n",
        "pub fn f(s: &mid::S) -> u8 {\n    let s = s;\n    s.m()\n}\n",
    );
    assert_eq!(found, leaf());
}

#[test]
fn a_method_call_on_a_type_alias_of_a_dependency_names_the_member() {
    let found = pairs(
        "pub type T = leaf::S;\n",
        "pub fn f(s: &mid::T) -> u8 {\n    s.m()\n}\n",
    );
    assert_eq!(found, leaf());
}

#[test]
fn a_method_call_through_deref_names_the_member() {
    let mid = "pub struct W(pub leaf::S);\nimpl std::ops::Deref for W {\n    type Target = leaf::S;\n    \
               fn deref(&self) -> &leaf::S {\n        &self.0\n    }\n}\n";
    let found = pairs(mid, "pub fn f(w: &mid::W) -> u8 {\n    w.m()\n}\n");
    assert_eq!(found, leaf());
}

#[test]
fn a_method_call_on_a_generic_parameter_names_the_member() {
    // `mid` hands a value of `leaf::S` to a generic caller; the call is an inherent call on it.
    let mid = "pub fn with<R>(f: impl Fn(leaf::S) -> R) -> R {\n    f(leaf::S)\n}\n";
    let found = pairs(mid, "pub fn f() -> u8 {\n    mid::with(|s| s.m())\n}\n");
    assert_eq!(found, leaf());
}

#[test]
fn a_trait_impl_does_not_add_holder_reach_pairs() {
    let impl_trait = orphans(
        "pub fn get() -> impl leaf::Tr {\n    leaf::S\n}\n",
        "pub fn f() -> u8 {\n    mid::get().t()\n}\n",
    );
    assert!(impl_trait.is_empty());
    let boxed = orphans(
        "pub fn get() -> Box<dyn leaf::Tr> {\n    Box::new(leaf::S)\n}\n",
        "pub fn f() -> u8 {\n    mid::get().t()\n}\n",
    );
    assert!(boxed.is_empty());
    assert_eq!(pairs("", "pub fn f() {}\n"), vec![]);
}

#[test]
fn deriving_and_dropping_a_type_adds_no_holder_pair() {
    let files = [
        ("crates/Cargo.toml", "[workspace]\nmembers = [\"app\"]\n"),
        ("crates/app/Cargo.toml", "[package]\nname = \"app\"\n"),
        ("crates/app/src/lib.rs", "mod a;\nmod b;\n"),
        ("crates/app/src/a.rs", "fn f(_: crate::b::Thing) {}\n"),
        (
            "crates/app/src/b.rs",
            "#[derive(Debug)]\npub struct Thing;\nimpl Drop for Thing { fn drop(&mut self) {} }\n",
        ),
    ];
    let facts = run(&files, false);
    assert!(!facts.gaps.iter().any(|gap| {
        let data = gap.data.data();
        data.source_module.as_ref().map(|name| name.as_str()) == Some("ns.app.a")
            && data.module.as_ref().map(|name| name.as_str()) == Some("ns.app.b")
    }));
}

/// A member of a block in the file of its type is a candidate too (#1571): a value that `mid`
/// returns names no `leaf`, so the call gives the pair gap `app.a -> leaf`, never silence. Before
/// #1571 this was the open false-PASS class of the edge model that this test pinned.
#[test]
fn a_method_in_the_file_of_its_type_on_a_value_of_a_dependency_gives_a_pair_gap() {
    let found = pairs(
        "pub fn get() -> leaf::S {\n    leaf::S\n}\n",
        "pub fn f() -> u8 {\n    mid::get().own()\n}\n",
    );
    assert_eq!(found, vec![("ns.app.a".to_owned(), "ns.leaf".to_owned())]);
}
