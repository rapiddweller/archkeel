// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: the collector marks the written imports that need no compiler (#3118).

fn lines(text: &str) -> Vec<i64> {
    let file = syn::parse_file(text).unwrap();
    let mut lines: Vec<_> = super::read(&file).into_iter().map(|at| at.0).collect();
    lines.dedup();
    lines
}

#[test]
fn only_code_that_every_build_compiles_has_a_place() {
    assert_eq!(
        lines("use a::b;\nuse a::{c, d as e, f::*};\nfn g() { a::h() }\n#[derive(Clone)]\nstruct S(a::T);\n"),
        [1, 2, 3, 5]
    );
    assert_eq!(
        lines("#[inline]\n#[cfg_attr(x, allow(y))]\nfn g() { a::h() }\n"),
        [3]
    );
    for hidden in [
        "#[cfg(x)]\nuse a::b;\n",
        "#[cfg(x)]\nfn g() { a::h() }\n",
        "fn g() { #[cfg(x)]\n a::h(); }\n",
        "#[cfg(x)]\nmod m { use a::b; }\n",
        "#![cfg(x)]\nuse a::b;\n",
        "#[rewrites]\nfn g() { a::h() }\n",
        "#[cfg_attr(x, rewrites)]\nfn g() { a::h() }\n",
        "macro_rules! m { () => { a::h() } }\n",
        "#[doc = a::m!()]\npub(in a::b) struct S;\n",
    ] {
        assert_eq!(lines(hidden), [0_i64; 0], "{hidden}");
    }
    assert_eq!(lines("m!(a::h());\na::m!();\n"), [1, 2]);
}
