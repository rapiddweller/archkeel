// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: the package identity of the Dart reply, plus `package_name` for
// `archkeel-runner` manifest detection (OD-4). All parsing goes through `saphyr` (YAML 1.2).

use super::*;

fn check(text: &str, name: Option<&str>) {
    let found = read(text.as_bytes());
    let expected = Pubspec {
        name: name.map(str::to_owned),
    };
    assert_eq!(found, expected, "{text:?}");
}

#[test]
fn a_declared_constraint_is_read_with_its_quotes_and_comments_removed() {
    check(
        "name: shop\nenvironment:\n  sdk: '>=3.0.0 <4.0.0'\n",
        Some("shop"),
    );
    let text = "name: 'shop' # c\nenvironment:\n  sdk: ^3.2.0 # pinned\n";
    check(text, Some("shop"));
    let text = "name: shop\nenvironment:\n  sdk: \"^3.0.0\"\ndependencies:\n  sdk: x\n";
    check(text, Some("shop"));
    let text = "# c\n\n  \nname:   \"shop\"  \nenvironment:\n  sdk: ^3.0.0 #x\n";
    check(text, Some("shop"));
    let text = "name: shop\renvironment:\r  sdk: ^3.0.0\r";
    check(text, Some("shop"));
    // In YAML 1.2, `#` without preceding whitespace is part of the scalar, not a comment.
    let text = "name: shop\nenvironment:\n  sdk: ^3.0.0#x\n";
    check(text, Some("shop"));
    // Flow mappings are valid YAML 1.2 and parsed cleanly by `saphyr`.
    let text = "name: shop\nenvironment: {sdk: ^3.0.0}\n";
    check(text, Some("shop"));
}

#[test]
fn the_package_name_uses_real_yaml_parsing_via_saphyr() {
    check("name: shop\n", Some("shop"));
    assert_eq!(
        package_name("name: my_app # inline comment\n"),
        Ok(Some("my_app".to_owned()))
    );
    assert_eq!(
        package_name("name: \"quoted_app\"\n"),
        Ok(Some("quoted_app".to_owned()))
    );
    assert_eq!(
        package_name("name: 'single_quoted'\n"),
        Ok(Some("single_quoted".to_owned()))
    );
    // `#` without whitespace is part of the scalar `"shop#x"`, which is not a valid Dart identifier.
    check("name: shop#x\n", None);
    // Duplicate keys are rejected as invalid YAML by `saphyr`.
    check("name: shop\nname: other\n", None);
    assert!(package_name("name: shop\nname: other\n").is_err());
    check("name: 9bad\n", None);
    assert_eq!(package_name("name: 9bad\n"), Ok(None));
    // A leading UTF-8 BOM is valid YAML 1.2 and stripped by `saphyr`.
    check("\u{feff}name: shop\n", Some("shop"));
}

#[test]
fn an_invalid_yaml_pubspec_has_no_package_name() {
    let invalid_yaml_cases = [
        "name: shop\nenvironment:\n  sdk: ^3.0.0\n  sdk: ^3.1.0\n",
        "name: shop\nenvironment:\n  flutter: '>=3.0.0'\n   sdk: ^3.0.0\n",
        "name: shop\nenvironment:\n\tsdk: ^3.0.0\n",
        "name: shop\nenvironment:\nenvironment:\n  sdk: ^3.0.0\n",
    ];
    for text in invalid_yaml_cases {
        check(text, None);
    }
    check("name: shop\nenvironment:\n  sdk:\n", Some("shop"));
    check("name: shop\nenvironment: not_a_map\n", Some("shop"));
    check("name: shop\nenvironment:\n  sdk: '*'\n", Some("shop"));
    assert_eq!(read(b"\xff"), Pubspec { name: None });
}
