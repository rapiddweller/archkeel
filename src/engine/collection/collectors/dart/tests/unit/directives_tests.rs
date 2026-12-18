// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use crate::parse::DartParser;
use crate::syntax::ConcernKind;

fn targets(src: &str) -> (Vec<Option<String>>, Vec<ConcernKind>) {
    let syntax = DartParser::new().unwrap().directives(src.as_bytes()).syntax;
    let targets = syntax.directives.into_iter().map(|d| d.target).collect();
    let concerns = syntax.concerns.into_iter().map(|c| c.kind).collect();
    (targets, concerns)
}

#[test]
fn literal_and_raw_directive_uris_decode_across_forms() {
    let cases = [
        ("import 'a.dart';", Some("a.dart")),
        ("import \"a.dart\";", Some("a.dart")),
        ("import r'a$b.dart';", Some("a$b.dart")),
        ("import r'''a$b.dart''';", Some("a$b.dart")),
        ("import r\"a\\nb.dart\";", Some("a\\nb.dart")),
        ("import 'a\\'b.dart';", Some("a'b.dart")),
        ("import 'a\\\\' 'b.dart';", Some("a\\b.dart")),
        ("import /* c */ 'a' 'b.dart';", Some("ab.dart")),
        ("import '''x''';", Some("x")),
        ("import '';", Some("")),
        (
            "import '\\n\\t\\x41\\u0041\\u{1F600}\\$';",
            Some("\n\tAA\u{1F600}$"),
        ),
        ("import '\\b\\f\\v\\\\';", Some("\u{8}\u{c}\u{b}\\")),
    ];
    for (src, expected) in cases {
        let (found, concerns) = targets(src);
        assert_eq!(found, vec![expected.map(str::to_owned)], "{src}");
        assert!(concerns.is_empty(), "{src}: {concerns:?}");
    }
}

#[test]
fn interpolated_surrogate_and_unknown_escape_uris_stay_unsupported() {
    for src in [
        "import '$a.dart';",
        "import '${a}.dart';",
        "import '${'foo'}.dart';",
        "import 'a' '$b.dart';",
        "import 'a$1.dart';",
        "import 'a\\q.dart';",
        "import '\\uD800';",
        "import '\\u{110000}';",
        "import '\\u{1234567}';",
        "import '\\u{}';",
    ] {
        let (found, concerns) = targets(src);
        assert_eq!(found, vec![None], "{src}");
        assert!(
            concerns.contains(&ConcernKind::UnsupportedDirective),
            "{src}: {concerns:?}"
        );
    }
}
