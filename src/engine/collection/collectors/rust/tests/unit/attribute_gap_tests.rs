// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: collection coverage. The expansion of an attribute or a derive holds no rule (AD-4107).

use super::collect::tests::run;
use crate::scan::scan;
use std::collections::BTreeSet;

#[test]
fn an_attribute_or_a_derive_gives_no_gap_at_any_syntax_position() {
    for item in [
        "#[mac::hide] fn f() {}",
        "#[mac::hide] struct S;",
        "#[mac::hide] enum E { V }",
        "#[mac::hide] impl S {}",
        "#[mac::hide] trait T {}",
        "impl S { #[mac::hide] fn f() {} }",
        "trait T { #[mac::hide] fn f(); }",
        "struct S { #[mac::hide] f: u8 }",
        "enum E { #[mac::hide] V }",
        "fn f() { #[mac::hide] let x = 1; }",
        "fn f() { let x = #[mac::hide] 1; }",
        "extern \"C\" { #[mac::hide] fn f(); }",
        "#[mac::hide] mod m {}",
        "#[mac::hide] use x::y;",
        "#[cfg_attr(unix, mac::hide)] fn f() {}",
        "fn f(#[mac::hide] x: u8) {}",
        "fn f() { match 0 { #[mac::hide] _ => () } }",
        "struct S<#[mac::hide] T>(T);",
        "fn f() { #![mac::hide] }",
        "#[derive(mac::Hide)] struct S;",
        "use mac::*; #[derive(Clone)] struct S;",
        "#![no_implicit_prelude] #[clippy::hide] fn f() {}",
        "#[serde(default)] struct S;",
    ] {
        let found = scan(item, &BTreeSet::new(), false).unwrap();
        assert_eq!(found.concerns, [], "{item}");
    }
}

#[test]
fn builtins_and_tools_do_not_add_attribute_gaps() {
    let text = r#"
        #[derive(Clone, Debug, Default)] #[repr(C)] #[must_use] #[non_exhaustive] struct Plain;
        #[derive(Default)] enum E { #[default] A }
        #[rustfmt::skip] #[clippy::has_significant_drop] #[diagnostic::on_unimplemented(message = "x")]
        #[allow(dead_code)] fn f() {}
    "#;
    let facts = run(
        &[
            (
                "crates/Cargo.toml",
                "[package]\nname=\"app\"\nedition=\"2021\"",
            ),
            ("crates/src/lib.rs", text),
        ],
        false,
    );
    assert!(facts.gaps.is_empty());
}

#[test]
fn explicit_std_imports_do_not_withhold_plain_prelude_attributes() {
    let found = run(
        &[
            (
                "crates/Cargo.toml",
                "[package]\nname=\"app\"\nedition=\"2021\"",
            ),
            (
                "crates/src/lib.rs",
                "use std::collections::BTreeMap; #[derive(Debug)] struct S; #[test] fn plain() {}",
            ),
        ],
        false,
    );
    assert!(found.gaps.is_empty(), "{:?}", found.gaps);
}
