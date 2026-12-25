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

#[test]
fn flat_inventory_does_not_attribute_companion_methods_to_a_class() {
    let source = "class A {\n companion object {\n fun nested() = 0\n }\n fun direct() = 1\n}\nfun outside() = 2\n";
    let items = declarations(source).unwrap();
    assert!(
        matches!(items.as_slice(),
            [Item::Class { name: class, kind: ClassKind::Class, owner: None }, Item::Gap(_), Item::Method { name, owner }, Item::Function(function)]
            if &source[class.clone()] == "A" && owner == class && &source[name.clone()] == "direct" && &source[function.clone()] == "outside"
        ),
        "{items:?}"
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
