// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use crate::parse::DartParser;

/// Each written call as `(expression, called name, scope)`.
fn sites(text: &str) -> Vec<(String, String, String)> {
    DartParser::new()
        .unwrap()
        .directives(text.as_bytes())
        .calls
        .into_iter()
        .map(|call| (call.expression, call.site.excerpt, call.scope.join(".")))
        .collect()
}

#[test]
fn each_call_form_names_its_callee_and_its_called_name() {
    let text = "void f() { g(1); a.b(2); a?.c(); x..d()..e(); new A.n(); const A(); g<int>(); (h)(); p.q.r(); }\n";
    let found = sites(text);
    let expected = [
        ("g", "g"),
        ("a.b", "b"),
        ("a?.c", "c"),
        ("..d", "d"),
        ("..e", "e"),
        ("new A.n", "n"),
        ("const A", "A"),
        ("g<int>", "g"),
        ("(h)", "(h)"),
        ("p.q.r", "r"),
    ];
    let pairs: Vec<(&str, &str)> = found
        .iter()
        .map(|(expression, name, _)| (expression.as_str(), name.as_str()))
        .collect();
    assert_eq!(pairs, expected);
    assert!(found.iter().all(|(_, _, scope)| scope == "f"));
}

#[test]
fn overlapping_receivers_keep_bounded_text_and_distinct_sites() {
    let text = format!(
        "final x = '{}'{};",
        "😀".repeat(250_000),
        ".trim()".repeat(128)
    );
    let parsed = DartParser::new().unwrap().directives(text.as_bytes());
    assert!(parsed.syntax.complete);
    assert_eq!(parsed.calls.len(), 128);
    assert!(parsed.calls.iter().all(|call| {
        call.expression.len() <= 400
            && call.expression.starts_with('…')
            && call.expression.ends_with(".trim")
            && !call.expression.contains('�')
            && &text[call.site.start_byte..call.site.end_byte] == "trim"
    }));
}

#[test]
fn a_call_belongs_to_its_function_or_method_and_else_to_the_module() {
    let text = "final top = a();\n\
        class C { void m() { void local() { b(); } c(); } int get g => d(); static void s() => e(); }\n\
        mixin M { void mm() { f(); } }\n\
        extension X on C { void x() { h(); } }\n";
    let scopes: Vec<(String, String)> = sites(text)
        .into_iter()
        .map(|(expression, _, scope)| (expression, scope))
        .collect();
    let expected = [
        ("a", ""),
        ("b", "C.m"),
        ("c", "C.m"),
        ("d", ""),
        ("e", "C.s"),
        ("f", "M.mm"),
        ("h", "X.x"),
    ];
    let scopes: Vec<(&str, &str)> = scopes
        .iter()
        .map(|(e, s)| (e.as_str(), s.as_str()))
        .collect();
    assert_eq!(scopes, expected);
}
