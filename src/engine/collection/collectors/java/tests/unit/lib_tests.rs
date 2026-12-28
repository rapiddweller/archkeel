// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

/// Each reported declaration as `kind owner.name`, and each symbol gap as `gap name`.
fn reported(source: &str) -> Vec<String> {
    let text = |range: &Range<usize>| source[range.clone()].to_owned();
    let items = declarations(source).unwrap();
    items
        .iter()
        .filter_map(|item| match item {
            Item::Class {
                name, kind, owner, ..
            } => {
                let owner = owner.as_ref().map_or_else(String::new, |at| text(at) + ".");
                Some(format!("{} {owner}{}", kind.as_str(), text(name)))
            }
            Item::Method { name, owner, .. } => {
                Some(format!("method {}.{}", text(owner), text(name)))
            }
            Item::Constructor { name, owner, .. } => {
                Some(format!("constructor {}.{}", text(owner), text(name)))
            }
            Item::SymbolGap(name) => Some(format!("gap {}", text(name))),
            Item::Gap(_) => Some("parser gap".to_owned()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_member_belongs_to_the_type_that_encloses_it() {
    assert_eq!(
        reported(
            "class A { class B { void nested() {} } void direct() {} } \
             interface I { void f(); interface J { default void g() {} } } \
             enum E { X, Y; E() {} int h() { return 0; } } \
             record R(int a) { R { } R(String s) { this(0); } static class S {} } \
             @interface N { String value(); }"
        ),
        [
            "class A",
            "class A.B",
            "method B.nested",
            "method A.direct",
            "protocol I",
            "method I.f",
            "protocol I.J",
            "method J.g",
            "enum E",
            "constructor E.E",
            "method E.h",
            "class R",
            "constructor R.R",
            "constructor R.R",
            "class R.S",
            "protocol N",
            "method N.value",
        ]
    );
}

#[test]
fn equal_names_keep_their_own_owner() {
    let source = "class A { class X { void a() {} } } class B { class X { void b() {} } }";
    let owners: Vec<_> = declarations(source)
        .unwrap()
        .into_iter()
        .filter_map(|item| match item {
            Item::Method { name, owner, .. } => Some((&source[name], owner.start)),
            _ => None,
        })
        .collect();
    let second = source.rfind('X').unwrap();
    assert_eq!(owners, [("a", source.find('X').unwrap()), ("b", second)]);
}

#[test]
fn local_and_anonymous_code_is_no_member_of_the_type_around_it() {
    assert_eq!(
        reported(
            "class A { static { class L1 { void a() {} } } { class L2 {} } \
             Runnable r = () -> { class L3 {} }; \
             Object o = new Object() { void b() {} class L4 {} }; \
             int i = switch (0) { default: class L5 {} yield 1; }; \
             void m() { class L6 { L6() {} } } void after() {} } \
             enum E { X { void c() {} }; void d() {} }"
        ),
        [
            "class A",
            "gap L1",
            "gap a",
            "gap L2",
            "gap L3",
            "gap b",
            "gap L4",
            "gap L5",
            "method A.m",
            "gap L6",
            "gap L6",
            "method A.after",
            "enum E",
            "gap c",
            "method E.d",
        ]
    );
}

#[test]
fn damaged_syntax_keeps_its_gap() {
    let found = reported("class A { class B { void ok() {} } void broken( } class C { C() {} }");
    assert!(found.contains(&"parser gap".to_owned()), "{found:?}");
    assert!(found.contains(&"method B.ok".to_owned()), "{found:?}");
}

#[test]
fn calls_name_only_the_published_method_around_them() {
    let source =
        "class A { int f = field(); A() { ctor(); } void m() { x.a().b(); run(() -> lambda()); \
        new B(arg()) { int v = anonymous(); void n() { inner(); } }; after(); } \
        void o() { class L { void p() { local(); } } } }";
    let calls: Vec<_> = declarations(source)
        .unwrap()
        .into_iter()
        .filter_map(|item| match item {
            Item::Call { callee, caller, .. } => {
                Some((&source[callee], caller.map(|name| &source[name])))
            }
            _ => None,
        })
        .collect();
    let m = Some("m");
    assert_eq!(
        calls,
        [
            ("field", None),
            ("ctor", Some("A")),
            ("x.a().b", m),
            ("x.a", m),
            ("run", m),
            ("lambda", m),
            ("B", m),
            ("arg", m),
            ("anonymous", None),
            ("inner", None),
            ("after", m),
            ("local", None),
        ]
    );
}

#[test]
fn a_created_type_is_named_without_its_type_arguments() {
    let source = "class A { void m() { new ArrayList<String>(); new a.b.C<>(); } }";
    let callees: Vec<_> = declarations(source)
        .unwrap()
        .into_iter()
        .filter_map(|item| match item {
            Item::Call { callee, .. } => Some(&source[callee]),
            _ => None,
        })
        .collect();
    assert_eq!(callees, ["ArrayList", "a.b.C"]);
}

/// Each reported callable with the source text up to its end.
fn callables(source: &str) -> Vec<&str> {
    declarations(source)
        .unwrap()
        .into_iter()
        .filter_map(|item| match item {
            Item::Method { name, end, .. } | Item::Constructor { name, end, .. } => {
                Some(&source[name.start..end])
            }
            _ => None,
        })
        .collect()
}

#[test]
fn a_callable_ends_after_its_body() {
    let source =
        "class A {\n A() {\n f();\n }\n void m() {\n new Object() { void n() {\n } };\n }\n}\n\
        interface I {\n void f();\n}\n";
    assert_eq!(
        callables(source),
        [
            "A() {\n f();\n }",
            "m() {\n new Object() { void n() {\n } };\n }",
            "f();",
        ]
    );
}
