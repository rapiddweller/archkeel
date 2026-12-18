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
fn the_language_version_is_the_first_override_line() {
    type Case = (&'static [u8], Option<&'static str>, Option<(usize, usize)>);
    let cases: [Case; 6] = [
        (
            b"// @dart=2.11\nvoid main() {}\n",
            Some("2.11"),
            Some((0, 13)),
        ),
        (
            b"\n\n  // @dart=3.13  \n\nclass A {}\n",
            Some("3.13"),
            Some((0, 20)),
        ),
        (
            b"  //  @dart=02.012.5\t\r\nclass A {}\n",
            Some("2.12"),
            None,
        ),
        (b"// @dart=3.x\n// @dart=3.0\n", Some("3.0"), None),
        (b"class A {} // @dart=2.0\n", None, None),
        (b"// @dart=9.0", Some("9.0"), Some((0, 12))),
    ];
    for (text, version, error) in cases {
        let syntax = parse(text);
        assert_eq!(syntax.language_version.as_deref(), version);
        let span = syntax
            .concerns
            .iter()
            .find(|item| item.kind == ConcernKind::LanguageVersionError)
            .map(|item| (item.span.start_byte, item.span.end_byte));
        assert_eq!(span, error, "{}", String::from_utf8_lossy(text));
    }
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
fn an_unclosed_comment_spans_to_the_end_of_the_source() {
    let syntax = parse(b"class A {}\n/* a /* b */\n");
    let concern = syntax
        .concerns
        .iter()
        .find(|item| item.message.contains("nested block comment"))
        .unwrap();
    assert_eq!((concern.span.start_byte, concern.span.end_byte), (11, 24));
}

fn version_error(text: &[u8]) -> bool {
    parse(text)
        .concerns
        .iter()
        .any(|item| item.kind == ConcernKind::LanguageVersionError)
}

#[test]
fn the_supported_range_is_2_12_through_3_12() {
    // `version < (2, 12) or version > (3, 12)` in `_language_version`.
    assert!(!version_error(b"// @dart=3.12\n"));
    assert!(!version_error(b"// @dart=2.12\n"));
    assert!(version_error(b"// @dart=3.13\n"));
    assert!(version_error(b"// @dart=2.11\n"));
}

#[test]
fn a_version_number_over_4300_written_digits_is_out_of_range() {
    // Python `int` raises `ValueError` here, also when the digits are leading zeros.
    let mut minor = b"// @dart=3.".to_vec();
    minor.extend([b'0'; 5000]);
    minor.extend(b"1\n");
    assert!(version_error(&minor));
    let mut major = b"// @dart=".to_vec();
    major.extend([b'0'; 4400]);
    major.extend(b"3.0\n");
    assert!(version_error(&major));
    // 4 300 digits still convert in Python: `3.1`, in range.
    let mut limit = b"// @dart=3.".to_vec();
    limit.extend([b'0'; 4299]);
    limit.extend(b"1\n");
    let syntax = parse(&limit);
    assert_eq!(syntax.language_version.as_deref(), Some("3.1"));
    assert!(syntax.complete);
}

#[test]
fn a_code_point_that_unicode_14_does_not_assign_gives_an_encoding_concern() {
    let syntax = parse("var a = 1;\nvar s = 'x\u{10d40}';\n".as_bytes());
    let found: Vec<(&str, usize, usize)> = syntax
        .concerns
        .iter()
        .map(|c| {
            (
                c.message.as_str(),
                c.span.line,
                c.span.end_byte - c.span.start_byte,
            )
        })
        .collect();
    let message = "Dart source holds a code point that Unicode 14 does not assign.";
    assert_eq!(found, [(message, 2, 4)]);
    assert_eq!(syntax.first_error.unwrap().line, 2);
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

#[test]
fn counter_examples_for_language_version_override_and_dart_constructs() {
    let cases: &[(&str, Vec<u8>, bool, Vec<&str>)] = &[
        (
            "dart-2.9-before-imports",
            b"// @dart=2.9\nimport 'b.dart';\nclass A { String s; A(this.s); }\n".to_vec(),
            false,
            vec!["LanguageVersionError"],
        ),
        (
            "dart-1.9-before-imports",
            b"// @dart=1.9\nimport 'b.dart';\nclass A {}\n".to_vec(),
            false,
            vec!["LanguageVersionError"],
        ),
        (
            "dart-foo-unparseable-override",
            b"// @dart=foo\nimport 'b.dart';\nclass A {}\n".to_vec(),
            true,
            vec![],
        ),
        (
            "dart-2.0-inside-multiline-string",
            b"const s = '''\n// @dart=2.0\n''';\nclass A {}\n".to_vec(),
            false,
            vec!["LanguageVersionError"],
        ),
        (
            "dart-2.0-after-declaration",
            b"class A {}\n// @dart=2.0\n".to_vec(),
            false,
            vec!["LanguageVersionError"],
        ),
        (
            "dart-2.9-with-dart3-constructs",
            b"// @dart=2.9\nimport 'b.dart';\nlate final int x = 1;\nfinal r = (1, a: 2);\nint f((int, int) p) => switch (p) { (var a, var b) => a + b };\n".to_vec(),
            false,
            vec!["LanguageVersionError"],
        ),
        (
            "dart-2.9-with-pre212-typedef-and-new",
            b"// @dart=2.9\nimport 'b.dart';\ntypedef int OldOp(int a, int b);\nvar obj = new Object();\n".to_vec(),
            false,
            vec!["LanguageVersionError", "unsupported_declaration"],
        ),
        (
            "dart-late-as-identifier",
            b"import 'b.dart';\nint late = 1;\n".to_vec(),
            true,
            vec![],
        ),
        (
            "dart-required-as-identifier",
            b"import 'b.dart';\nint required = 2;\n".to_vec(),
            true,
            vec![],
        ),
        (
            "dart-huge-999-4301-digits",
            format!("// @dart={}.0\nclass A {{}}\n", "9".repeat(4301)).into_bytes(),
            false,
            vec!["LanguageVersionError"],
        ),
    ];
    for (name, bytes, expected_complete, expected_kinds) in cases {
        let syntax = parse(bytes);
        let kinds: Vec<&str> = syntax.concerns.iter().map(|c| c.kind.as_str()).collect();
        assert_eq!(syntax.complete, *expected_complete, "{name}: {kinds:?}");
        assert_eq!(kinds, *expected_kinds, "{name}");
    }
}
