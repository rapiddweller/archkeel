// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// The expected values come from the Python collector of release 4.0.1 (Python 3.11).
// The test that compared whole files is deleted with the Python core.

use super::*;

fn parse(text: &[u8]) -> Syntax {
    DartParser::new().unwrap().directives(text).syntax
}

#[test]
fn the_first_error_is_the_first_error_concern_by_byte_and_kind() {
    let syntax = parse(b"mixin M on A {}\n// \xff\nclass A {}\nclass {\n");
    let found: Vec<(&str, usize, usize)> = syntax
        .concerns
        .iter()
        .map(|c| (c.kind.as_str(), c.span.line, c.span.start_byte))
        .collect();
    assert_eq!(
        found,
        [
            ("unsupported_declaration", 1, 0),
            ("invalid_encoding", 2, 19),
            ("syntax_error", 4, 32)
        ]
    );
    let first = syntax.first_error.unwrap();
    assert_eq!((first.line, first.start_byte), (2, 19));
    assert!(!syntax.complete);
}

#[test]
fn an_invalid_utf8_sequence_gives_the_python_error_range() {
    // Python `UnicodeDecodeError`: start 11, end 13 (the maximal invalid prefix).
    let syntax = parse(b"class A {}\n\xe2\x82(");
    let concern = syntax
        .concerns
        .iter()
        .find(|item| item.kind == ConcernKind::InvalidEncoding)
        .unwrap();
    assert_eq!((concern.span.start_byte, concern.span.end_byte), (11, 13));
    assert_eq!(concern.span.excerpt, "\u{fffd}");
    assert_eq!(syntax.first_error.unwrap().start_byte, 11);
}

#[test]
fn a_tree_deeper_than_the_limit_gives_one_syntax_concern() {
    let deep = format!("var x = {}1{};", "(".repeat(1000), ")".repeat(1000));
    let syntax = parse(deep.as_bytes());
    let deep_concerns = syntax
        .concerns
        .iter()
        .filter(|item| item.message.contains("nests deeper"))
        .count();
    assert_eq!(deep_concerns, 1);
    assert!(syntax.first_error.is_some());
    let shallow = format!("var x = {}1{};", "(".repeat(800), ")".repeat(800));
    assert!(parse(shallow.as_bytes()).complete);
}

#[test]
fn valid_unicode_15_and_interpolated_comment_delimiters_parse_cleanly() {
    for (name, src) in [
        ("unicode-15-rohingya", "var a = 1;\nvar s = 'x\u{10d40}';\n"),
        ("unicode-15-emoji", "class A { final s = '\u{1fae8}'; }\n"),
        (
            "interpolated-comment-open",
            "var s = '${'/*'}';\nclass A {}\n",
        ),
    ] {
        let syntax = parse(src.as_bytes());
        assert!(syntax.complete, "{name}: {:?}", syntax.concerns);
        assert!(syntax.first_error.is_none(), "{name}");
    }
}

/// The deepest node below the root of `text`, counted from 0 as `Walk::depth` counts it.
fn max_depth(text: &str) -> usize {
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&tree_sitter_dart::LANGUAGE.into())
        .unwrap();
    let tree = parser.parse(text, None).unwrap();
    let mut nodes = walk(tree.root_node());
    let mut deepest = 0;
    while nodes.next().is_some() {
        deepest = deepest.max(nodes.depth);
    }
    deepest
}

#[test]
fn the_depth_limit_flags_depth_900_and_not_899() {
    let nested = |count: usize| format!("var x = {}1{};", "(".repeat(count), ")".repeat(count));
    let count = (850..950)
        .find(|count| max_depth(&nested(*count)) == MAX_DEPTH - 1)
        .unwrap();
    assert!(parse(nested(count).as_bytes()).complete);
    let deeper = nested(count + 1);
    assert_eq!(max_depth(&deeper), MAX_DEPTH);
    let syntax = parse(deeper.as_bytes());
    let deep = syntax
        .concerns
        .iter()
        .filter(|item| item.message.contains("nests deeper"))
        .count();
    assert_eq!(deep, 1);
}

/// The enclosing item of each mirror operation: the anchor of an approval hashes it.
fn mirror_items(text: &str) -> Vec<String> {
    let mirrors = DartParser::new()
        .unwrap()
        .directives(text.as_bytes())
        .mirrors;
    mirrors
        .into_iter()
        .map(|operation| operation.item)
        .collect()
}

#[test]
fn the_anchor_item_keeps_the_labels_of_the_first_native_release() {
    // AD-4430: the grammar crate names other node kinds. An approval binds the anchor, so the
    // labels and the bounds of the expression stay those of the first native release.
    let text = "import 'dart:mirrors';\n\
        final top = reflect(1);\n\
        class A { factory A.f() { reflect(2); return A(); } void m() { reflect(3); } }\n\
        mixin M { void n() { reflect(4); } }\n\
        extension type T<V>(int i) { void t() { reflect(5); } }\n\
        enum E { a; int get g => reflect(6).hashCode; }\n";
    assert_eq!(
        mirror_items(text),
        [
            "[]",
            "[[\"class_definition\",\"A\"]]",
            "[[\"class_definition\",\"A\"],[\"function_signature\",\"m\"]]",
            "[[\"function_signature\",\"n\"]]",
            "[[\"extension_type_declaration\",\"T\"],[\"function_signature\",\"t\"]]",
            "[[\"enum_declaration\",\"E\"],[\"getter_signature\",\"g\"]]",
        ]
    );
    let mirrors = DartParser::new()
        .unwrap()
        .directives(text.as_bytes())
        .mirrors;
    let top = mirrors.first().unwrap().expression.clone();
    assert_eq!(&text.as_bytes()[top], b"top = reflect(1)");
}

#[test]
fn an_external_field_is_a_written_field() -> Result<(), String> {
    // AD-4430: the vendored grammar dropped `external` fields, for example the fields of an FFI
    // struct. The grammar crate reads them as declarations of the class.
    let text = "final class Point extends Struct {\n  @Int32()\n  external int x;\n  external Pointer<Void> next;\n}\n";
    let declarations = DartParser::new()?.directives(text.as_bytes()).declarations;
    let [declaration] = declarations.as_slice() else {
        return Err(format!("one declaration, found {}", declarations.len()));
    };
    let crate::syntax::DeclarationBody::Class { fields, .. } = &declaration.body else {
        return Err("Point must be a class".into());
    };
    let found: Vec<(&str, usize)> = fields
        .iter()
        .map(|(name, span)| (name.as_str(), span.line))
        .collect();
    assert_eq!(found, [("x", 3), ("next", 4)]);
    Ok(())
}

type ParseCase<'a> = (&'a str, Vec<u8>, bool, &'a [&'a str], &'a [&'a str]);

fn assert_parse_cases(cases: &[ParseCase<'_>]) {
    for (name, bytes, expected_complete, expected_kinds, expected_targets) in cases {
        let syntax = parse(bytes);
        let kinds: Vec<&str> = syntax.concerns.iter().map(|c| c.kind.as_str()).collect();
        let targets: Vec<&str> = syntax
            .directives
            .iter()
            .filter_map(|d| d.target.as_deref())
            .collect();
        assert_eq!(syntax.complete, *expected_complete, "{name}: {kinds:?}");
        assert_eq!(kinds.as_slice(), *expected_kinds, "{name}");
        assert_eq!(targets.as_slice(), *expected_targets, "{name}");
    }
}

#[test]
fn counter_examples_for_language_version_override_and_dart_constructs() {
    let huge = format!("// @dart={}.0\nclass A {{}}\n", "9".repeat(4301)).into_bytes();
    let cases: &[ParseCase<'_>] = &[
        (
            "dart-2.9-before-imports",
            b"// @dart=2.9\nimport 'b.dart';\nclass A { String s; A(this.s); }\n".to_vec(),
            true,
            &[],
            &["b.dart"],
        ),
        (
            "dart-1.9-before-imports",
            b"// @dart=1.9\nimport 'b.dart';\nclass A {}\n".to_vec(),
            true,
            &[],
            &["b.dart"],
        ),
        (
            "dart-foo-unparseable-override",
            b"// @dart=foo\nimport 'b.dart';\nclass A {}\n".to_vec(),
            true,
            &[],
            &["b.dart"],
        ),
        (
            "dart-2.0-inside-multiline-string",
            b"const s = '''\n// @dart=2.0\n''';\nclass A {}\n".to_vec(),
            true,
            &[],
            &[],
        ),
        (
            "dart-2.0-after-declaration",
            b"class A {}\n// @dart=2.0\n".to_vec(),
            true,
            &[],
            &[],
        ),
        (
            "dart-2.9-with-dart3-constructs",
            b"// @dart=2.9\nimport 'b.dart';\nlate final int x = 1;\nfinal r = (1, a: 2);\nint f((int, int) p) => switch (p) { (var a, var b) => a + b };\n".to_vec(),
            true,
            &[],
            &["b.dart"],
        ),
        (
            "dart-2.9-with-pre212-typedef-and-new",
            b"// @dart=2.9\nimport 'b.dart';\ntypedef int OldOp(int a, int b);\nvar obj = new Object();\n".to_vec(),
            false,
            &["unsupported_declaration"],
            &["b.dart"],
        ),
        (
            "dart-late-as-identifier",
            b"import 'b.dart';\nint late = 1;\n".to_vec(),
            true,
            &[],
            &["b.dart"],
        ),
        (
            "dart-required-as-identifier",
            b"import 'b.dart';\nint required = 2;\n".to_vec(),
            true,
            &[],
            &["b.dart"],
        ),
        ("dart-huge-999-4301-digits", huge, true, &[], &[]),
        (
            "dart-2.9-broken-syntax",
            b"// @dart=2.9\nimport 'b.dart'\nclass Model {\n".to_vec(),
            false,
            &["syntax_error", "syntax_error"],
            &["b.dart"],
        ),
    ];
    assert_parse_cases(cases);
}

#[test]
fn counter_examples_for_r4_version_overrides_and_overflow() {
    let cases: &[ParseCase<'_>] = &[
        (
            "dart-2.7-before-imports",
            b"// @dart=2.7\nimport 'b.dart';\nclass A { String s; A(this.s); }\n".to_vec(),
            true,
            &[],
            &["b.dart"],
        ),
        (
            "dart-20-digit-overflow",
            b"// @dart=99999999999999999999.0\nimport 'b.dart';\nclass A {}\n".to_vec(),
            true,
            &[],
            &["b.dart"],
        ),
        (
            "dart-3.10-dot-shorthand",
            b"import 'b.dart';\nenum E { a, b }\nE pick() => .a;\n".to_vec(),
            true,
            &[],
            &["b.dart"],
        ),
    ];
    assert_parse_cases(cases);
}

#[test]
fn counter_examples_for_tree_sitter_unclosed_comments_and_unicode_utf8() {
    let mut ts_parser = tree_sitter::Parser::new();
    ts_parser
        .set_language(&tree_sitter_dart::LANGUAGE.into())
        .unwrap();

    // Every unclosed block comment case must fail in tree-sitter-dart itself AND in DartParser.
    for (name, bytes) in [
        ("open-at-start", b"/* a".as_slice()),
        ("nested-unclosed", b"/* /* */"),
        ("after-raw-string", b"r'\\' /*"),
        ("after-triple-and-nested", b"'''a''' /* /* */ */ /*"),
        ("after-strings", b"\"/*\" r\"x\" /*"),
        ("nested-after-class", b"class A {}\n/* a /* b */\n"),
        ("trailing-after-expr", b"final x = 1 /* unclosed"),
        ("after-closed-comment", b"/* ok */ /*"),
        ("hiding-import", b"class A {} /* import 'b.dart';"),
    ] {
        let tree = ts_parser.parse(bytes, None).unwrap();
        assert!(
            tree.root_node().has_error(),
            "tree-sitter-dart must flag {name} as error"
        );
        let syntax = parse(bytes);
        assert!(!syntax.complete, "{name}");
        assert!(syntax.first_error.is_some(), "{name}");
        assert!(
            syntax
                .concerns
                .iter()
                .any(|c| c.kind == ConcernKind::SyntaxError),
            "{name}: {:?}",
            syntax.concerns
        );
    }

    // Valid Dart interpolation holding `'/*'` and Unicode 15+ code points parse cleanly in tree-sitter.
    for (name, src) in [
        (
            "interpolated-comment-open",
            "var s = '${'/*'}';\nclass A {}\n",
        ),
        ("unicode-15-emoji", "class A { final s = '\u{1fae8}'; }\n"),
        ("unicode-15-rohingya", "var s = 'x\u{10d40}';\n"),
    ] {
        let tree = ts_parser.parse(src.as_bytes(), None).unwrap();
        assert!(
            !tree.root_node().has_error(),
            "tree-sitter-dart must accept valid Dart {name}"
        );
    }

    // Invalid UTF-8 bytes in comments or strings must always produce InvalidEncoding.
    for (name, bytes) in [
        (
            "invalid-utf8-comment",
            b"// \xff\xfe\nclass A {}\n".as_slice(),
        ),
        ("invalid-utf8-string", b"var s = '\xff';\n"),
        ("truncated-utf8", b"class A {}\n\xe2\x82("),
    ] {
        let syntax = parse(bytes);
        assert!(!syntax.complete, "{name}");
        assert!(syntax.first_error.is_some(), "{name}");
        assert!(
            syntax
                .concerns
                .iter()
                .any(|c| c.kind == ConcernKind::InvalidEncoding),
            "{name}: {:?}",
            syntax.concerns
        );
    }
}
