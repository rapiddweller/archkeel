// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn a_module_starts_where_the_namespace_starts() {
    assert_eq!(
        module_for("src/app/x/y.py", "app", crate::test_minor(12)).as_deref(),
        Some("app.x.y")
    );
    assert_eq!(
        module_for("src/app/__init__.py", "app", crate::test_minor(12)).as_deref(),
        Some("app")
    );
    assert_eq!(
        module_for("a/app/b/app/c.py", "app.b", crate::test_minor(12)).as_deref(),
        Some("app.b.app.c")
    );
    assert_eq!(
        module_for("app/a.b.py", "app", crate::test_minor(12)).as_deref(),
        Some("app.a.b")
    );
    assert_eq!(module_for("other/x.py", "app", crate::test_minor(12)), None);
    assert_eq!(package_for("app.x.y"), "app.x");
    assert_eq!(package_for("app"), "app");
}

#[test]
fn the_repr_quotes_as_python_does() {
    assert_eq!(repr("a'b"), "\"a'b\"");
    assert_eq!(repr("a'b\""), "'a\\'b\"'");
    assert_eq!(repr("é\\"), "'é\\\\'");
}

#[test]
fn a_module_name_follows_the_suffix_rule_of_the_python_version() {
    for minor in [11, 12] {
        assert_eq!(
            module_for("src/app/..py", "app", crate::test_minor(minor)).as_deref(),
            Some("app..")
        );
    }
    // 3.13 refuses the stem `.` with a `ValueError`, as a name outside the namespace.
    assert_eq!(
        module_for("src/app/..py", "app", crate::test_minor(13)),
        None
    );
    assert_eq!(
        module_for("src/app/...py", "app", crate::test_minor(13)).as_deref(),
        Some("app...")
    );
    // 3.14 splits as `os.path.splitext`: leading dots never start the suffix.
    assert_eq!(
        module_for("src/app/..py", "app", crate::test_minor(14)).as_deref(),
        Some("app...py")
    );
    assert_eq!(
        module_for("src/app/...py", "app", crate::test_minor(14)).as_deref(),
        Some("app....py")
    );
    assert_eq!(
        module_for("src/app/a..py", "app", crate::test_minor(14)).as_deref(),
        Some("app.a.")
    );
    assert_eq!(
        module_for("src/app/.h.py", "app", crate::test_minor(14)).as_deref(),
        Some("app..h")
    );
    assert_eq!(
        module_for("src/app/.py", "app", crate::test_minor(14)).as_deref(),
        Some("app..py")
    );
}

#[test]
fn the_repr_escapes_what_python_does_not_print() {
    let shadowed = Shadowed {
        file: "src/app/a.py".to_owned(),
        module: "app.a\u{a0}b\u{85}".to_owned(),
    };
    let message = shadowed.message();
    assert!(message.contains("'app.a\\xa0b\\x85'"), "{message}");
}
