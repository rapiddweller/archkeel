// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: the wiring of Dart into `archkeel-runner` (#880, AD-1263). The edges that the survey
// gives for each form of a Dart directive, by the rules of Dart and the files that exist. The
// expected edges are written here, not read from an earlier output.

use archkeel_source::test_tree::Tree;
use serde_json::json;

use super::{edge_rows, gap_rows, survey};

const PUBSPEC: &str = "name: shop\nenvironment:\n  sdk: ^3.4.0\n";

fn surveyed(files: &[(&str, &str)]) -> super::Survey {
    let mut all = vec![("pubspec.yaml", PUBSPEC)];
    all.extend_from_slice(files);
    let tree = Tree::new(&all);
    let request = json!({
        "protocol_version": "18.0.0",
        "source": {"root": tree.path(), "git_head": "0".repeat(40), "dirty": false},
        "scope": {"roots": ["lib"], "namespace": "shop", "exclude_test_sources": false},
        "resolver": {"language": "dart"},
    });
    survey(
        &crate::import_survey::reply::decode(request.to_string().as_bytes()).unwrap(),
        false,
        tree.listed_now(),
    )
    .unwrap()
}

#[test]
fn each_form_of_a_directive_gives_the_edges_that_dart_defines() {
    let main = "import 'dart:io';\n\
        import 'package:http/http.dart' as http;\n\
        import 'package:shop/b.dart' show B;\n\
        import './d.dart';\n\
        import 'c.dart' deferred as c;\n\
        import 'stub.dart' if (dart.library.io) 'io.dart';\n\
        export 'e.dart' hide Hidden;\n\
        part 'main_part.dart';\n";
    let found = surveyed(&[
        ("lib/main.dart", main),
        ("lib/main_part.dart", "part of 'main.dart';\n"),
        ("lib/b.dart", ""),
        ("lib/c.dart", ""),
        ("lib/d.dart", ""),
        ("lib/e.dart", ""),
        ("lib/stub.dart", ""),
        ("lib/io.dart", ""),
    ]);
    // A platform, a package, a `package:` path of this package and a relative path name modules; a
    // deferred import is an import; a conditional import names each library that it may load; an
    // export is a re-export; a part is no edge: it belongs to its library.
    assert_eq!(
        edge_rows(&found),
        [
            "shop.main export shop.e",
            "shop.main import dart.io",
            "shop.main import http.http",
            "shop.main import shop.b",
            "shop.main import shop.c",
            "shop.main import shop.d",
            "shop.main import shop.io",
            "shop.main import shop.stub",
        ]
    );
    assert_eq!(found.parts.len(), 1);
    assert!(gap_rows(&found).is_empty(), "{:?}", gap_rows(&found));
}

#[test]
fn an_import_of_a_file_that_does_not_exist_is_a_gap_and_no_edge_to_a_module() {
    let found = surveyed(&[("lib/a.dart", "import 'gone.dart';\n")]);
    assert!(!edge_rows(&found)
        .iter()
        .any(|row| row.ends_with("shop.gone")));
    assert!(!gap_rows(&found).is_empty());
}

fn surveyed_raw(files: &[(&str, &str)]) -> Result<super::Survey, String> {
    let tree = Tree::new(files);
    let request = json!({
        "protocol_version": "18.0.0",
        "source": {"root": tree.path(), "git_head": "0".repeat(40), "dirty": false},
        "scope": {"roots": ["lib"], "namespace": "shop", "exclude_test_sources": false},
        "resolver": {"language": "dart"},
    });
    survey(
        &crate::import_survey::reply::decode(request.to_string().as_bytes()).unwrap(),
        false,
        tree.listed_now(),
    )
}

#[test]
fn counter_examples_for_pubspec_sdk_constraints_in_survey() {
    for (pubspec, source) in [
        (
            "name: shop\nenvironment:\n  sdk: '>=2.10.0 <3.0.0'\n",
            "import 'b.dart';\nclass A { String s; A(this.s); }\n",
        ),
        ("name: shop\n", "import 'b.dart';\n"),
        (
            "name: shop\nenvironment:\n  sdk: bad_constraint\n",
            "import 'b.dart';\n",
        ),
    ] {
        let found = surveyed_raw(&[
            ("pubspec.yaml", pubspec),
            ("lib/a.dart", source),
            ("lib/b.dart", "class B {}\n"),
        ])
        .unwrap();
        assert_eq!(edge_rows(&found), ["shop.a import shop.b"]);
        assert!(gap_rows(&found).is_empty(), "{pubspec}");
        assert!(found.coverage.full_scope);
    }

    let malformed_yaml = surveyed_raw(&[
        (
            "pubspec.yaml",
            "name: shop\nenvironment:\n  sdk: ^3.0.0\n  sdk: ^3.1.0\n",
        ),
        ("lib/a.dart", "class A {}\n"),
    ]);
    assert!(malformed_yaml.is_err());

    let broken_pre_ns = surveyed_raw(&[
        (
            "pubspec.yaml",
            "name: shop\nenvironment:\n  sdk: '>=2.10.0 <3.0.0'\n",
        ),
        ("lib/a.dart", "// @dart=2.9\nimport 'b.dart'\nclass A {\n"),
        ("lib/b.dart", ""),
    ])
    .unwrap();
    assert_eq!(gap_rows(&broken_pre_ns).get("SyntaxError"), Some(&1));
    assert!(!broken_pre_ns.coverage.full_scope);
}

#[test]
fn counter_examples_for_language_version_overrides_in_survey() {
    let huge = format!("// @dart={}.0\nimport 'b.dart';\n", "9".repeat(4301));
    for source in [
        "// @dart=2.9\nimport 'b.dart';\nlate final int x = 1;\nfinal r = (1, a: 2);\n",
        "// @dart=1.9\nimport 'b.dart';\n",
        "// @dart=foo\nimport 'b.dart';\n",
        "import 'b.dart';\nconst s = '''\n// @dart=2.0\n''';\n",
        &huge,
    ] {
        let found = surveyed(&[("lib/a.dart", source), ("lib/b.dart", "class B {}\n")]);
        assert_eq!(edge_rows(&found), ["shop.a import shop.b"]);
        assert!(gap_rows(&found).is_empty(), "{source}");
        assert!(found.coverage.full_scope);
    }
}

#[test]
fn counter_examples_for_directive_uri_and_string_literals_in_survey() {
    // Non-literal or invalid directive URIs must remain UNKNOWN (never resolved edges or PASS).
    for (name, src, expected_gap) in [
        (
            "simple-interp",
            "import '$a.dart';\nconst a = 'b';\n",
            "DartUriNotLiteral",
        ),
        (
            "braced-interp",
            "import '${a}.dart';\nconst a = 'b';\n",
            "DartUriNotLiteral",
        ),
        (
            "nested-string-interp",
            "import '${'foo'}.dart';\n",
            "DartUriNotLiteral",
        ),
        (
            "second-adjacent-interp",
            "import 'a' '$b.dart';\nconst b = 'c';\n",
            "DartUriNotLiteral",
        ),
        (
            "conditional-interp",
            "import 'stub.dart' if (dart.library.io) '$x.dart';\n",
            "DartUriNotLiteral",
        ),
        (
            "unknown-escape",
            "import 'a\\q.dart';\n",
            "DartUriNotLiteral",
        ),
        ("empty-uri", "import '';\n", "DartUnsupportedUri"),
        ("uppercase-raw", "import R'a$b.dart';\n", "SyntaxError"),
    ] {
        let found = surveyed(&[("lib/a.dart", src), ("lib/stub.dart", "const s = 1;\n")]);
        let gaps = gap_rows(&found);
        assert!(
            gaps.contains_key(expected_gap),
            "{name}: expected {expected_gap}, got {gaps:?}"
        );
        assert!(!found.coverage.full_scope, "{name}");
    }

    // Annotated and comment-separated adjacent literal URIs resolve cleanly without DartUriNotLiteral.
    for (name, src) in [
        ("annotated", "@Deprecated('x')\nimport 'b.dart';\n"),
        ("adjacent-comment", "import /* c */ 'b' '.dart';\n"),
    ] {
        let found = surveyed(&[("lib/a.dart", src), ("lib/b.dart", "class B {}\n")]);
        assert_eq!(edge_rows(&found), ["shop.a import shop.b"], "{name}");
        assert!(
            gap_rows(&found).is_empty(),
            "{name}: {:?}",
            gap_rows(&found)
        );
        assert!(found.coverage.full_scope, "{name}");
    }

    // Escaped quote inside URI is decoded without triggering DartUriNotLiteral.
    let escaped = surveyed(&[("lib/a.dart", "import 'a\\'b.dart';\n")]);
    let escaped_gaps = gap_rows(&escaped);
    assert!(
        !escaped_gaps.contains_key("DartUriNotLiteral"),
        "{escaped_gaps:?}"
    );
    assert!(escaped_gaps.contains_key("DartTargetMissing"));

    // Raw string URI with `$` treats `$` literally (Dart spec) rather than DartUriNotLiteral.
    let raw_dollar = surveyed(&[("lib/a.dart", "import r'a$b.dart';\n")]);
    let raw_gaps = gap_rows(&raw_dollar);
    assert!(!raw_gaps.contains_key("DartUriNotLiteral"), "{raw_gaps:?}");
    assert!(raw_gaps.contains_key("DartTargetMissing"));

    // Form feed (`\x0c`) is not Dart spec whitespace, so `FileFact.blank` is false (stricter).
    let blanks = surveyed(&[
        ("lib/spaces.dart", " \t\r\n"),
        ("lib/formfeed.dart", "\x0c\n"),
    ]);
    let blank_map: std::collections::BTreeMap<&str, bool> = blanks
        .files
        .iter()
        .map(|f| (f.rel_path.as_str(), f.blank))
        .collect();
    assert_eq!(blank_map.get("lib/spaces.dart"), Some(&true));
    assert_eq!(blank_map.get("lib/formfeed.dart"), Some(&false));
}
