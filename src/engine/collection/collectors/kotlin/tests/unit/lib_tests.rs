// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn written_imports() -> Result<(), Failure> {
    let text = "package a.b\nimport io.foo.*\nimport io.bar.X as Y\n";
    let sites = collect(text)?;
    assert_eq!(sites.len(), 3);
    assert_eq!(sites[0].syntax, Syntax::Package(8..11));
    assert_eq!(
        sites[1].syntax,
        Syntax::Import {
            path: 19..25,
            wildcard: true,
            alias: None
        }
    );
    assert_eq!(
        sites[2].syntax,
        Syntax::Import {
            path: 35..43,
            wildcard: false,
            alias: Some(47..48)
        }
    );
    Ok(())
}

#[test]
fn nested_calls_preserve_lexical_owner_and_byte_positions() -> Result<(), Failure> {
    let text = "// 日本\nclass Test {\n fun run() = a.b(c())\n}\nfun run() = c()\n";
    let sites = collect(text)?;
    assert_eq!(sites.len(), 6, "{sites:?}");
    assert_eq!(sites[1].enclosing, Some(0));
    assert_eq!(sites[2].enclosing, Some(1));
    assert_eq!(sites[3].enclosing, Some(1));
    assert_eq!(sites[4].enclosing, None);
    assert_eq!(sites[5].enclosing, Some(4));
    assert_eq!(&text[sites[2].span.clone()], "a.b(c())");
    assert!(matches!(&sites[2].syntax, Syntax::Call(range) if &text[range.clone()]=="a.b"));
    assert_ne!(sites[3].span, sites[5].span);
    assert_eq!(collect(text)?, sites);
    Ok(())
}

#[test]
fn declarations_remain_distinct() -> Result<(), Failure> {
    let text = "interface I\nclass C\nobject O\ntypealias T = C\nval v = 1\nfun f() = v\n";
    let sites = collect(text)?;
    let definitions: Vec<_> = sites
        .iter()
        .filter_map(|site| match &site.syntax {
            Syntax::Definition(kind, name) => Some((*kind, &text[name.clone()])),
            _ => None,
        })
        .collect();
    use Declaration::*;
    assert_eq!(
        definitions,
        [
            (Interface, "I"),
            (Class, "C"),
            (Object, "O"),
            (TypeAlias, "T"),
            (Property, "v"),
            (Function, "f")
        ]
    );
    Ok(())
}

#[test]
fn recover_and_mark_damage() -> Result<(), Failure> {
    let sites = collect("fun ok() = 1\nfun broken(\n")?;
    assert!(sites.iter().any(|site| site.syntax == Syntax::Gap));
    assert!(sites
        .iter()
        .any(|site| matches!(site.syntax, Syntax::Definition(Declaration::Function, _))));
    Ok(())
}

#[test]
fn empty_and_comments_are_not_calls() -> Result<(), Failure> {
    assert!(collect("")?.is_empty());
    assert!(collect("// hello()\n/* run() */")?.is_empty());
    let sites = collect("val x = \"fake()\"")?;
    assert!(!sites
        .iter()
        .any(|site| matches!(site.syntax, Syntax::Call(_))));
    Ok(())
}

#[test]
fn constructor_parameters_require_val_or_var() -> Result<(), Failure> {
    let source = "class A(val id: Int, var name: String, other: Int)\n";
    let sites = collect(source)?;
    let names: Vec<_> = sites
        .iter()
        .filter_map(|site| match &site.syntax {
            Syntax::Definition(Declaration::Property, name) => Some(&source[name.clone()]),
            _ => None,
        })
        .collect();
    assert_eq!(names, ["id", "name"]);
    Ok(())
}

#[test]
fn named_companion_owns_functions() -> Result<(), Failure> {
    let source = "class A {\n companion object Named {\n fun f() = g()\n }\n}\n";
    let sites = collect(source)?;
    assert!(
        matches!(&sites[1].syntax, Syntax::Definition(Declaration::Object, name) if &source[name.clone()] == "Named")
    );
    assert_eq!(sites[2].enclosing, Some(1));
    assert_eq!(sites[3].enclosing, Some(2));
    Ok(())
}

#[test]
fn constructors_keep_callee_and_arguments() -> Result<(), Failure> {
    let source = "@Ann(1)\nclass C : pkg.B<Int>(load())\nclass D : Base {\n constructor(i: Int) : super(i)\n constructor() : this(0)\n}\n";
    let sites = collect(source)?;
    assert!(
        !sites.iter().any(|site| site.syntax == Syntax::Gap),
        "{sites:?}"
    );
    assert_eq!(
        calls(source, &sites),
        [
            ("Ann", "Ann(1)"),
            ("pkg.B<Int>", "pkg.B<Int>(load())"),
            ("load", "load()"),
            ("super", "super(i)"),
            ("this", "this(0)")
        ]
    );
    Ok(())
}

#[test]
fn infix_and_qualified_calls_keep_written_spelling() -> Result<(), Failure> {
    let source = "fun f() = 1 to 2\nfun g() = 1.to(2)\nfun h() = left /*x*/ join right\n";
    let sites = collect(source)?;

    assert_eq!(
        calls(source, &sites),
        [
            ("to", "1 to 2"),
            ("1.to", "1.to(2)"),
            ("join", "left /*x*/ join right")
        ]
    );
    Ok(())
}

fn calls<'a>(source: &'a str, sites: &[Site]) -> Vec<(&'a str, &'a str)> {
    sites
        .iter()
        .filter_map(|site| match &site.syntax {
            Syntax::Call(callee) => Some((&source[callee.clone()], &source[site.span.clone()])),
            _ => None,
        })
        .collect()
}

#[test]
fn enum_entries_have_their_own_sites_and_lexical_scope() -> Result<(), Failure> {
    let source = "enum class E { A, B {\n fun f() = run()\n } }\n";
    let sites = collect(source)?;
    assert_eq!(sites.len(), 5, "{sites:?}");
    for (index, name) in [(1, "A"), (2, "B")] {
        assert_eq!(sites[index].enclosing, Some(0));
        assert!(
            matches!(&sites[index].syntax, Syntax::Definition(Declaration::EnumEntry, range) if &source[range.clone()] == name)
        );
    }
    assert_eq!(sites[3].enclosing, Some(2));
    assert_eq!(sites[4].enclosing, Some(3));
    Ok(())
}

#[test]
fn annotation_types_are_distinct_from_constructor_invocations() -> Result<(), Failure> {
    let source = "@file:Mark\npackage p\n@Ann class A\n@pkg.Other class B\n@Named(1)\nclass C\n";
    let sites = collect(source)?;
    let names: Vec<_> = sites
        .iter()
        .filter_map(|site| match site.syntax {
            Syntax::Annotation => Some(&source[site.span.clone()]),
            _ => None,
        })
        .collect();
    assert_eq!(names, ["Mark", "Ann", "pkg.Other"]);
    assert_eq!(calls(source, &sites), [("Named", "Named(1)")]);
    Ok(())
}

/// Each reported declaration as `kind owner.name`, and each gap as `gap name`.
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
            Item::Function { name, .. } => Some(format!("function {}", text(name))),
            Item::Gap(name) => Some(format!("gap {}", text(name))),
            _ => None,
        })
        .collect()
}

#[test]
fn a_member_belongs_to_the_type_that_encloses_it() {
    let source = "class A {\n companion object {\n fun nested() = 0\n }\n constructor(i: Int)\n fun direct() = 1\n}\n\
        fun outside() = 2\ninterface I {\n fun f()\n object O {\n fun g() = 3\n }\n}\n\
        enum class E {\n X;\n fun h() = 4\n}\ntypealias T = A\n";
    assert_eq!(
        reported(source),
        [
            "class A",
            "class A.companion",
            "method companion.nested",
            "constructor A.constructor",
            "method A.direct",
            "function outside",
            "protocol I",
            "method I.f",
            "class I.O",
            "method O.g",
            "enum E",
            "gap X",
            "method E.h",
            "gap T",
        ]
    );
}

#[test]
fn a_body_after_a_delegate_call_still_holds_members() {
    let source = "class A(b: B) : B by b.wrap() {\n fun f() {}\n object O\n}\nclass C(b: B) : B by b, D {\n fun g() {}\n}\n";
    assert_eq!(
        reported(source),
        [
            "class A",
            "method A.f",
            "class A.O",
            "class C",
            "method C.g"
        ]
    );
}

#[test]
fn a_type_after_annotations_keeps_its_members_and_a_block_lends_none_to_the_file() {
    let source = "@A\n@K\ninterface T {\n fun i(): K = r\n}\ninterface C {\n}\nif (x) {\n fun s() {}\n class L\n}\n";
    assert_eq!(
        reported(source),
        [
            "protocol T",
            "method T.i",
            "protocol C",
            "gap if (x) {\n fun s() {}\n class L\n}"
        ]
    );
}

#[test]
fn a_function_with_context_parameters_keeps_its_owner() {
    // Reduced from valid code that an earlier grammar refused.
    let source = "internal object EmptyIntersectionTypeChecker {\n    context(c: TypeSystemInferenceExtensionContext)\n    fun computeEmptyIntersectionEmptiness(): EmptyIntersectionTypeInfo? {\n        for (i in types.indices) {\n            for (j in i + 1 until types.size) {\n                if (typeInfo.kind.isDefinitelyEmpty) {}\n            }\n        }\n    }\n    private fun computeByHavingCommonSubtype(): EmptyIntersectionTypeInfo? {\n            if (type.typeConstructor is IntersectionTypeConstructorMarker) {}\n    }\n}\n";
    assert_eq!(
        reported(source),
        [
            "class EmptyIntersectionTypeChecker",
            "method EmptyIntersectionTypeChecker.computeEmptyIntersectionEmptiness",
            "method EmptyIntersectionTypeChecker.computeByHavingCommonSubtype",
        ]
    );
}

#[test]
fn an_identifier_after_a_parser_error_is_no_name() {
    let source = "class % A {\n fun m() {}\n}\nfun f() {}\n";
    assert_eq!(
        reported(source),
        ["gap class % A {\n fun m() {}\n}", "gap %", "function f"]
    );
}

#[test]
fn a_damaged_file_does_not_stop_the_scan() {
    // An earlier grammar doubled its time with each repeated line.
    let source = format!(
        "\"\"{{e\nd{{}}\n\\f(\"a\")\n{}",
        "val a = B<C>()\n".repeat(20)
    );
    assert!(reported(&source).iter().any(|item| item.starts_with("gap")));
}

#[test]
fn a_line_break_before_a_lambda_arrow_gives_a_gap_and_no_lost_definition() {
    // Valid Kotlin: a known limit of the grammar (AD-4450).
    let source = "fun f() = m.map { k\n  ->\n  k.b()\n}\nfun g() {}\n";
    assert_eq!(reported(source), ["function f", "gap k", "function g"]);
}

#[test]
fn a_declaration_that_the_grammar_reads_as_an_expression_gives_a_gap_and_no_call(
) -> Result<(), Failure> {
    // Valid Kotlin: a known limit of the grammar (AD-4450).
    let tail = "class Raw(val c: Int) : Response {\n fun last() = c()\n}\nfun end() {}\n";
    for (misread, rest) in [
        // https://github.com/fwcd/tree-sitter-kotlin/issues/342
        ("public sealed interface Response {\n public companion object {\n  public fun of(): Response = Raw(1)\n }\n}", ""),
        ("internal enum class E { A; public companion object { } }", ""),
        // https://github.com/fwcd/tree-sitter-kotlin/issues/343
        ("internal val B.p", "\n get() = 1"),
    ] {
        let annotation = "@Ann(1)\n";
        let source = format!("{annotation}{misread}{rest}\n{tail}");
        let gap = format!("gap {misread}");
        assert_eq!(
            reported(&source),
            [&gap, "class Raw", "gap c", "method Raw.last", "function end"]
        );
        assert_eq!(calls(&source, &collect(&source)?), [("Ann", "Ann(1)"), ("c", "c()")]);
    }
    Ok(())
}

#[test]
fn only_a_declaration_is_no_gap_at_the_top_level() -> Result<(), Failure> {
    let allowed = "#!/usr/bin/env kotlin\n@file:A\npackage p\nimport q.R\n// c\n/* c */\n/** c */\n@B class C\n\
        object O\nfun f() {}\ntypealias T = C\nval C.g: Int\n get() = 1\nvar C.h\n get() = 1\n set(v) {}\n";
    let sites = collect(allowed)?;
    assert!(
        !sites.iter().any(|site| site.syntax == Syntax::Gap),
        "{sites:?}"
    );
    for statement in [
        "a",
        "a b c",
        "f(x())",
        "-a",
        "a < b",
        "a = f()",
        "for (i in f()) {}",
    ] {
        let source = format!("class C\n{statement}\nclass D\n");
        let gap = format!("gap {statement}");
        assert_eq!(reported(&source), ["class C", &gap, "class D"]);
        assert_eq!(calls(&source, &collect(&source)?), []);
    }
    Ok(())
}

#[test]
fn local_and_anonymous_code_is_no_member_of_the_type_around_it() {
    let source = "class A(p: Any = object {\n fun a() {}\n}) {\n init {\n fun b() {}\n class L1\n }\n\
        constructor(i: Int) : this() {\n fun c() {}\n }\n fun m() {\n class L2 {\n fun d() {}\n }\n }\n}\n\
        enum class E {\n X {\n fun e() {}\n }\n}\n";
    assert_eq!(
        reported(source),
        [
            "class A",
            "gap a",
            "gap b",
            "gap L1",
            "constructor A.constructor",
            "gap c",
            "method A.m",
            "gap L2",
            "gap d",
            "enum E",
            "gap X",
            "gap e",
        ]
    );
}

#[test]
fn a_prefix_operator_is_not_part_of_the_callee() -> Result<(), Failure> {
    let source = "fun f() {\n !e()\n ++a.b()\n a!!()\n !e(x)(y)\n (!a).b()\n}\n";
    let sites = collect(source)?;
    let callees: Vec<_> = calls(source, &sites).into_iter().map(|c| c.0).collect();
    assert_eq!(callees, ["e", "a.b", "a!!", "e(x)", "e", "(!a).b"]);
    Ok(())
}

#[test]
fn calls_name_the_function_around_them() {
    let source = "val top = a()\nclass C {\n val p = b()\n fun m() {\n val v = c()\n }\n}\n";
    let callers: Vec<_> = declarations(source)
        .unwrap()
        .into_iter()
        .filter_map(|item| match item {
            Item::Call { callee, caller, .. } => {
                Some((&source[callee], caller.map(|name| &source[name])))
            }
            _ => None,
        })
        .collect();
    assert_eq!(callers, [("a", None), ("b", None), ("c", Some("m"))]);
}

/// Each reported callable with the source text up to its end.
fn callables(source: &str) -> Vec<&str> {
    declarations(source)
        .unwrap()
        .into_iter()
        .filter_map(|item| match item {
            Item::Method { name, end, .. }
            | Item::Constructor { name, end, .. }
            | Item::Function { name, end } => Some(&source[name.start..end]),
            _ => None,
        })
        .collect()
}

#[test]
fn a_callable_ends_after_its_body() {
    let source =
        "class A {\n constructor(i: Int) {\n i.f()\n }\n fun m() {\n fun local() {\n }\n }\n\
        fun e(s: String) =\n s.trim()\n}\nfun top() {\n}\ninterface I {\n fun f()\n}\n";
    assert_eq!(
        callables(source),
        [
            "constructor(i: Int) {\n i.f()\n }",
            "m() {\n fun local() {\n }\n }",
            "e(s: String) =\n s.trim()",
            "top() {\n}",
            "f()",
        ]
    );
}
