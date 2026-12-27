// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// A macro that the scan does not expand leaves a mark where it can hide a written path.

use archkeel_facts::data::GapEffect;
use archkeel_facts::GapFact;

use crate::collect::tests::run;

const LIB: &str = "mod a;\nmod b;\nmod m;\nmod y;\n";

/// The modules whose edges are open, and the titles of the gaps that hold each rule.
fn marks(m: &str, y: &str, a: &str) -> (Vec<String>, Vec<String>) {
    let files = [
        (
            "crates/app/Cargo.toml",
            "[package]\nname = \"app\"\nedition = \"2021\"\n",
        ),
        ("crates/app/src/lib.rs", LIB),
        ("crates/app/src/b.rs", "pub fn f() {}\n"),
        ("crates/app/src/m.rs", m),
        ("crates/app/src/y.rs", y),
        ("crates/app/src/a.rs", a),
    ];
    let (mut open, mut whole) = (Vec::new(), Vec::new());
    for gap in run(&files, false).gaps {
        match gap.payload() {
            GapFact::CollectionGap(data) => match &data.effect {
                Some(GapEffect::Edges { sources }) => {
                    open.extend(sources.iter().map(|name| name.as_str().to_owned()));
                }
                _ => whole.push(gap.title.clone()),
            },
            _ => whole.push(gap.title.clone()),
        }
    }
    (open, whole)
}

#[test]
fn a_caller_of_a_macro_that_writes_a_path_has_open_edges() {
    let direct = "#[macro_export]\nmacro_rules! go { () => { $crate::b::f() }; }\n";
    let nested = "macro_rules! inner { () => { crate::b::f() }; }\nmacro_rules! go { () => { inner!() }; }\n";
    let text = "macro_rules! go { () => { #[serde(with = \"crate::b\")] struct S; }; }\n";
    for (m, a) in [
        (direct, "fn t() { go!(); }\n"),
        (direct, "fn t() { crate::go!(); }\n"),
        (direct, "fn t() { println!(\"{}\", go!()); }\n"),
        (direct, "go!();\n"),
        (direct, "use crate::go as run;\nfn t() { run!(); }\n"),
        (nested, "fn t() { go!(); }\n"),
        (text, "go!();\n"),
    ] {
        assert_eq!(
            marks(m, "", a),
            (vec!["ns.app.a".to_owned()], vec![]),
            "{m}{a}"
        );
    }
}

#[test]
fn a_call_that_gives_the_rest_of_a_path_opens_the_edges_of_its_own_module() {
    let a = "macro_rules! go { ($n:ident) => { crate::$n::f() }; }\nfn t() { go!(b); }\n";
    assert_eq!(marks("", "", a), (vec!["ns.app.a".to_owned()], vec![]));
}

#[test]
fn a_macro_without_a_path_leaves_no_mark() {
    for m in [
        "macro_rules! go { ($($t:tt)*) => { eprintln!($($t)*) }; }\n",
        "macro_rules! go { ($e:expr) => { std::mem::drop($e) }; }\n",
        "macro_rules! go { ($t:ty) => { <$t>::default() }; }\n",
    ] {
        assert_eq!(
            marks(m, "", "fn t() { go!(1); }\n"),
            (vec![], vec![]),
            "{m}"
        );
    }
    let own = "macro_rules! go { () => { crate::b::f() }; }\nfn t() { go!(); }\n";
    assert_eq!(marks("", "", own), (vec![], vec![]));
    let outside =
        "#[derive(Clone, serde::Serialize)]\nstruct S;\nfn t() { anyhow::bail!(\"x\"); }\n";
    assert_eq!(marks("", "", outside), (vec![], vec![]));
}

#[test]
fn a_name_that_a_macro_call_can_import_has_no_known_target() {
    let whole = "A macro call in ns.app.y can add the name b".to_owned();
    let glob = format!("A glob import may bring in b: {whole}");
    let fill = "macro_rules! fill { ($p:path) => { pub use $p; }; }\nfill!(crate::b);\n";
    let take = "macro_rules! take { ($i:item) => { $i }; }\ntake!(pub use crate::b;);\n";
    for y in [fill, take] {
        for (a, title) in [
            ("fn t() { crate::y::b::f(); }\n", &whole),
            ("use crate::y::b;\nfn t() { b::f(); }\n", &whole),
            ("use crate::y::*;\nfn t() { b::f(); }\n", &glob),
        ] {
            let (_, found) = marks("", y, a);
            assert!(
                found
                    .iter()
                    .any(|gap| gap.starts_with(title.as_str()) || gap == &whole),
                "{y}{a}{found:?}"
            );
        }
    }
    let plain = "macro_rules! make { ($n:ident) => { pub struct $n; }; }\nmake!(Made);\n";
    let a = "fn t() { crate::y::Made::new(); }\n";
    assert_eq!(marks("", plain, a), (vec![], vec![]));
}

#[test]
fn the_user_of_a_procedural_macro_of_the_workspace_has_open_edges() {
    const MAC: &str = "extern crate proc_macro;\nuse proc_macro::TokenStream;\n\
        #[proc_macro_derive(Send, attributes(to))]\npub fn a(i: TokenStream) -> TokenStream { i }\n\
        #[proc_macro_attribute]\npub fn hide(_: TokenStream, i: TokenStream) -> TokenStream { i }\n\
        #[proc_macro]\npub fn call(i: TokenStream) -> TokenStream { i }\n";
    for (root, a) in [
        ("", "#[mac::hide]\nfn t() {}\n"),
        ("", "#[derive(Clone, mac::Send)]\nstruct S;\n"),
        (
            "#[macro_use]\nextern crate mac;\n",
            "#[derive(Send)]\nstruct S;\n",
        ),
        (
            "pub use mac::Send as Other;\n",
            "#[cfg_attr(unix, derive(crate::Other))]\nstruct S;\n",
        ),
        ("pub use mac::call;\n", "fn t() { crate::call!(); }\n"),
        ("", "wrap::items! { #[derive(mac::Send)] struct S; }\n"),
        ("", "fn t() { wrap::items! { #[mac::hide] fn u() {} } }\n"),
        (
            "",
            "macro_rules! own { () => { #[derive(mac::Send)] struct S; }; }\nown!();\n",
        ),
    ] {
        let files = [
            ("crates/Cargo.toml", "[workspace]\nmembers = [\"app\", \"mac\"]\n"),
            (
                "crates/mac/Cargo.toml",
                "[package]\nname = \"mac\"\nedition = \"2021\"\n[lib]\nproc-macro = true\n",
            ),
            ("crates/mac/src/lib.rs", MAC),
            (
                "crates/app/Cargo.toml",
                "[package]\nname = \"app\"\nedition = \"2021\"\n[dependencies]\nmac = { path = \"../mac\" }\n",
            ),
            ("crates/app/src/lib.rs", &format!("{root}mod a;\n")),
            ("crates/app/src/a.rs", a),
        ];
        let gaps = run(&files, false).gaps;
        let open = gaps.iter().any(|gap| {
            matches!(gap.payload(), GapFact::CollectionGap(data)
                if matches!(&data.effect, Some(GapEffect::Edges { sources })
                    if sources.iter().any(|name| name.as_str() == "ns.app.a")))
        });
        assert!(open, "{root}{a}{gaps:?}");
    }
}
