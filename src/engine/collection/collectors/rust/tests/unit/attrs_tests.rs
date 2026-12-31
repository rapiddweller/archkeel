// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: the scan of `mod` and `use` items. One fixture for each reason of UNKNOWN.

use super::*;

fn attrs(text: &str) -> Vec<Attribute> {
    let item: syn::ItemMod = syn::parse_str(&format!("{text}\nmod m;")).unwrap();
    item.attrs
}

fn hidden(text: &str, what: &str) -> Option<String> {
    hidden_by(&attrs(text), what)
}

#[test]
fn a_cfg_attr_with_a_lint_changes_nothing_and_any_other_may_add_a_path() {
    assert_eq!(
        hidden("#[cfg_attr(unix, allow(dead_code))]", "module"),
        None
    );
    let reason = hidden("#[cfg_attr(unix, path = \"x.rs\")]", "module").unwrap();
    assert!(reason.starts_with("A cfg_attr gates a module"), "{reason}");
    assert!(hidden("#[cfg_attr(unix, path = \"x.rs\")]", "use").is_some());
}

#[test]
fn builtins_and_tools_do_not_gate_a_module() {
    for text in [
        // `macro_use` only widens the scope of the macros of the module.
        "#[macro_use]",
        "#[path = \"x.rs\"]",
        "#[allow(dead_code)]",
        "#[clippy::x]",
        "/// doc",
        // A `cfg` keeps the written declaration.
        "#[cfg(unix)]",
        "#[cfg(not(test))]",
        "#[cfg(any())]",
    ] {
        assert_eq!(hidden(text, "module"), None, "{text}");
    }
}

#[test]
fn a_path_attribute_needs_a_string_literal() {
    assert_eq!(
        path_literal(&attrs("#[path = \"a/b.rs\"]")),
        Ok(Some("a/b.rs".to_owned()))
    );
    assert_eq!(path_literal(&attrs("#[allow(x)]")), Ok(None));
    assert_eq!(
        path_literal(&attrs("#[path = concat!(\"a\", \".rs\")]")),
        Err("A path attribute is not a string literal".to_owned())
    );
}

fn is_test(text: &str) -> bool {
    Scope::new(true, false, None).excludes(&attrs(text))
}

#[test]
fn all_alternatives_must_require_a_test_build() {
    let checked = BTreeSet::from(["probe".to_owned()]);
    let production = Scope::new(true, false, Some(&checked));
    for text in [
        r#"#[cfg(feature = "probe")]"#,
        r##"#[cfg(any(test, feature = r"probe",))]"##,
        r#"#[cfg(all(unix, any(test, feature = "\x70robe")),)]"#,
        r#"#[cfg(any(all(test, unix), all(feature = "probe", windows)))]"#,
    ] {
        let gates = attrs(text);
        assert!(production.excludes(&gates), "{text}");
        assert!(!Scope::new(false, false, Some(&checked)).excludes(&gates));
        assert!(!Scope::new(true, true, Some(&checked)).excludes(&gates));
        assert!(!Scope::new(true, false, None).excludes(&gates));
    }
    for text in [
        r#"#[cfg(any(test, feature = "probe", feature = "live"))]"#,
        r#"#[cfg(any(all(feature = "probe", unix), windows))]"#,
        r#"#[cfg(feature = "pro be")]"#,
        r#"#[cfg(feature = "probe-more")]"#,
        r#"#[cfg(not(feature = "probe"))]"#,
        r#"#[cfg_attr(feature = "probe", test)]"#,
        r#"#[cfg(any())]"#,
        r#"#[cfg(any(test,,feature = "probe"))]"#,
    ] {
        assert!(!production.excludes(&attrs(text)), "{text}");
    }
}

#[test]
fn only_a_build_that_needs_test_is_test_scope() {
    assert!(is_test("#[cfg(test)]"));
    assert!(is_test("#[test]"));
    assert!(is_test("#[cfg(all(test, feature = \"dump\"))]"));
    assert!(is_test("#[cfg(all(unix, all(test, windows)))]"));
    assert!(!is_test("#[cfg(any(test, unix))]"));
    assert!(!is_test("#[cfg(not(test))]"));
    assert!(!is_test("#[cfg_attr(test, derive(Debug))]"));
    assert!(!is_test("#[cfg(feature = \"test\")]"));
}

#[test]
fn a_test_attribute_of_a_crate_is_test_scope() {
    assert!(is_test("#[tokio::test]"));
    assert!(is_test("#[tokio::test(flavor = \"multi_thread\")]"));
    assert!(is_test("#[rstest]"));
    assert!(is_test("#[rstest(a, b)]"));
    assert!(!is_test("#[macros::rstest]"));
    assert!(!is_test("#[doc = \"test\"]"));
    assert!(!is_test("#[allow(dead_code)]"));
}
