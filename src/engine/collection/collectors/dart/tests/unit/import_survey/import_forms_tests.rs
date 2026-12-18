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
    )
}

#[test]
fn counter_examples_for_sdk_and_language_version_gates_in_survey() {
    // 1. Pre-null-safety pubspec sdk constraint on valid Dart 2.10 code.
    let pre_null_safety = surveyed_raw(&[
        (
            "pubspec.yaml",
            "name: shop\nenvironment:\n  sdk: '>=2.10.0 <3.0.0'\n",
        ),
        (
            "lib/a.dart",
            "import 'b.dart';\nclass A { String s; A(this.s); }\n",
        ),
        ("lib/b.dart", "class B {}\n"),
    ])
    .unwrap();
    assert_eq!(edge_rows(&pre_null_safety), ["shop.a import shop.b"]);
    assert_eq!(
        gap_rows(&pre_null_safety).get("SdkConstraintError"),
        Some(&1)
    );
    assert!(!pre_null_safety.coverage.full_scope);

    // 2. // @dart=2.9 before imports (and with Dart 3.x constructs).
    let dart_2_9 = surveyed(&[
        (
            "lib/a.dart",
            "// @dart=2.9\nimport 'b.dart';\nlate final int x = 1;\nfinal r = (1, a: 2);\n",
        ),
        ("lib/b.dart", "class B {}\n"),
    ]);
    assert!(edge_rows(&dart_2_9).is_empty());
    assert_eq!(gap_rows(&dart_2_9).get("LanguageVersionError"), Some(&1));
    assert!(!dart_2_9.coverage.full_scope);

    // 3. // @dart=1.9 vs // @dart=foo.
    let dart_1_9 = surveyed(&[
        ("lib/a.dart", "// @dart=1.9\nimport 'b.dart';\n"),
        ("lib/b.dart", ""),
    ]);
    assert_eq!(gap_rows(&dart_1_9).get("LanguageVersionError"), Some(&1));
    let dart_foo = surveyed(&[
        ("lib/a.dart", "// @dart=foo\nimport 'b.dart';\n"),
        ("lib/b.dart", ""),
    ]);
    assert!(gap_rows(&dart_foo).is_empty());
    assert_eq!(edge_rows(&dart_foo), ["shop.a import shop.b"]);
    assert!(dart_foo.coverage.full_scope);

    // 4. // @dart=2.0 inside a multiline string (false LanguageVersionError on origin/main).
    let in_string = surveyed(&[
        (
            "lib/a.dart",
            "import 'b.dart';\nconst s = '''\n// @dart=2.0\n''';\n",
        ),
        ("lib/b.dart", ""),
    ]);
    assert_eq!(gap_rows(&in_string).get("LanguageVersionError"), Some(&1));
    assert!(!in_string.coverage.full_scope);

    // 5. Missing environment.sdk passes; invalid sdk constraint is SdkConstraintError; malformed YAML refuses.
    let missing_sdk = surveyed_raw(&[
        ("pubspec.yaml", "name: shop\n"),
        ("lib/a.dart", "import 'b.dart';\n"),
        ("lib/b.dart", ""),
    ])
    .unwrap();
    assert!(gap_rows(&missing_sdk).is_empty());
    assert_eq!(edge_rows(&missing_sdk), ["shop.a import shop.b"]);

    let invalid_sdk = surveyed_raw(&[
        (
            "pubspec.yaml",
            "name: shop\nenvironment:\n  sdk: bad_constraint\n",
        ),
        ("lib/a.dart", "import 'b.dart';\n"),
        ("lib/b.dart", ""),
    ])
    .unwrap();
    assert_eq!(gap_rows(&invalid_sdk).get("SdkConstraintError"), Some(&1));

    let malformed_yaml = surveyed_raw(&[
        (
            "pubspec.yaml",
            "name: shop\nenvironment:\n  sdk: ^3.0.0\n  sdk: ^3.1.0\n",
        ),
        ("lib/a.dart", "class A {}\n"),
    ]);
    assert!(malformed_yaml.is_err());

    // 6. Huge integer (>4300 digits) in // @dart=999...
    let huge = format!("// @dart={}.0\nimport 'b.dart';\n", "9".repeat(4301));
    let huge_survey = surveyed(&[("lib/a.dart", &huge), ("lib/b.dart", "")]);
    assert_eq!(gap_rows(&huge_survey).get("LanguageVersionError"), Some(&1));
}
