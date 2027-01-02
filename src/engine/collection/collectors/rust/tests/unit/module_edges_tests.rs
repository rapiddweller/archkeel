// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: the host reads the module edges. Each fixture is a small workspace on disk.

use std::collections::BTreeSet;

use super::*;
use crate::collect::tests::{is_declared, run, APP, BASE, WORKSPACE};

const APP_MANIFEST: (&str, &str) = (
    "crates/app/Cargo.toml",
    "[package]\nname = \"app\"\nedition = \"2021\"\n",
);

/// The module edges: (kind, source, target, symbol, binding, level) without the crate edges.
type Row = (
    &'static str,
    String,
    String,
    Option<String>,
    Option<String>,
    i64,
);

fn module_edges(files: &[(&str, &str)]) -> Vec<Row> {
    let mut all = vec![APP_MANIFEST];
    all.extend_from_slice(files);
    let facts = run(&all, false);
    let mut rows: Vec<Row> = facts
        .imports
        .iter()
        .filter(|record| {
            record
                .payload()
                .data()
                .target_module
                .as_str()
                .starts_with("ns.app")
        })
        .filter(|record| {
            record
                .payload()
                .data()
                .source_module
                .as_str()
                .starts_with("ns.app")
        })
        .map(|record| {
            let data = record.payload().data();
            let kind = match record.payload() {
                ImportFact::Reexport(_) => "reexport",
                ImportFact::MacroBody(_) => "macro_body",
                _ => "import",
            };
            (
                kind,
                data.source_module.as_str().to_owned(),
                data.target_module.as_str().to_owned(),
                data.symbol.clone(),
                data.binding.clone(),
                data.relative_level,
            )
        })
        .collect();
    rows.sort();
    rows
}

fn row(kind: &'static str, from: &str, to: &str, symbol: Option<&str>, level: i64) -> Row {
    let binding = symbol.map(str::to_owned);
    (
        kind,
        from.to_owned(),
        to.to_owned(),
        symbol.map(str::to_owned),
        binding,
        level,
    )
}

#[test]
fn a_use_a_path_and_a_reexport_inside_a_crate_are_import_and_reexport_records() {
    let files = [
        ("crates/app/src/lib.rs", "mod a;\nmod b;\n"),
        (
            "crates/app/src/a.rs",
            "pub use crate::b::Shape;\nfn t() { super::b::make(); }",
        ),
        ("crates/app/src/b.rs", "pub struct Shape;\npub fn make() {}"),
    ];
    let found = module_edges(&files);
    let path: Row = (
        "import",
        "ns.app.a".to_owned(),
        "ns.app.b".to_owned(),
        Some("make".to_owned()),
        None,
        2,
    );
    let shape = row("reexport", "ns.app.a", "ns.app.b", Some("Shape"), 0);
    assert_eq!(found, [path, shape]);
}

#[test]
fn a_forbidden_edge_behind_a_local_name_a_glob_and_a_path_module_is_still_an_edge() {
    let files = [
        (
            "crates/app/src/lib.rs",
            "mod a;\nmod b;\n#[path = \"other.rs\"]\nmod c;\n",
        ),
        ("crates/app/src/b.rs", "pub fn make() {}"),
        ("crates/app/src/other.rs", "pub fn go() {}"),
        (
            "crates/app/src/a.rs",
            "use crate::b as local;\nuse crate::c::*;\nfn t() { local::make(); }",
        ),
    ];
    let found = module_edges(&files);
    let targets: BTreeSet<&str> = found.iter().map(|r| r.2.as_str()).collect();
    assert_eq!(targets, BTreeSet::from(["ns.app.b", "ns.app.c"]));
    // The glob names every name (`*`, AD-604) and binds none; the use leaf has its own binding.
    assert!(found
        .iter()
        .any(|r| r.2 == "ns.app.c" && r.3.as_deref() == Some("*") && r.4.is_none()));
}

#[test]
fn a_macro_body_is_an_edge_of_its_own_module_and_a_call_names_the_macro() {
    let files = [
        (
            "crates/app/src/lib.rs",
            "#[macro_use]\nmod macros;\nmod user;\nmod util;\n",
        ),
        (
            "crates/app/src/macros.rs",
            "macro_rules! build { () => { $crate::util::make() }; }",
        ),
        ("crates/app/src/util.rs", "pub fn make() {}"),
        ("crates/app/src/user.rs", "fn t() { build!(); }"),
    ];
    let found = module_edges(&files);
    let pairs: Vec<(&str, &str)> = found.iter().map(|r| (r.1.as_str(), r.2.as_str())).collect();
    assert_eq!(pairs, [("ns.app.macros", "ns.app.util")]);
    // The call names the macro. A rule against the module that declares it reads this name.
    let mut all = vec![APP_MANIFEST];
    all.extend_from_slice(&files);
    let facts = run(&all, false);
    let calls: Vec<_> = (facts.calls.iter())
        .filter_map(|record| match record.payload() {
            archkeel_facts::CallFact::Calls(data) => Some(data),
            _ => None,
        })
        .map(|data| (data.source_module.as_str(), data.open_name.as_deref()))
        .collect();
    // The macro writes `util::make`. Without compiler facts this name stays open at the macro.
    let expected = [
        ("ns.app.macros", Some("make")),
        ("ns.app.user", Some("build")),
    ];
    assert_eq!(calls, expected);
}

#[test]
fn a_use_with_an_unknown_first_name_stays_open() {
    for (source, open) in [
        ("use missing::item;", true),
        ("use ::missing::item;", true),
        ("use std::fmt;", false),
        ("use crate::b::f;", false),
        ("enum Kind { One }\nuse Kind::One;", false),
        ("mod inner { pub fn g() {} }\nuse inner::g;", false),
    ] {
        let files = [
            APP_MANIFEST,
            ("crates/app/src/lib.rs", "mod a;\nmod b;\n"),
            ("crates/app/src/a.rs", source),
            ("crates/app/src/b.rs", "pub fn f() {}\n"),
        ];
        let gaps = run(&files, false).gaps;
        assert_eq!(gaps.len(), usize::from(open), "{source}");
    }
}

/// Real places: zip 9.10.1 `src/datetime.rs:154` and rkyv 0.8.18 `src/impls/ext/hashbrown.rs:447`.
#[test]
fn a_macro_path_with_a_parameter_leaves_the_macro_and_each_call_open() {
    for (body, call, open) in [
        ("crate::$n::f()", "fn t() { go!(b); }", true),
        ("{ $crate::b::$n() }", "fn t() { vec![go!(f)]; }", true),
        ("crate $(::$n)*", "fn t() { go!(b); }", true),
        ("impl From<$n::Error> for S {}", "go!(jiff);", true),
        ("use $n::Error;", "mod inner { go!(jiff); }", true),
        ("use $n::*;", "go!(b);", true),
        ("crate::b::f($n)", "fn t() { go!(jiff); }", false),
        ("Vec::<$n>::new()", "fn t() { go!(jiff); }", false),
        ("const N: u8 = $n;", "go!(jiff);", false),
        ("use $crate::b::f;", "go!(jiff);", false),
    ] {
        let source = format!("macro_rules! go {{ ($n:ident) => {{ {body} }}; }}");
        let files = [
            APP_MANIFEST,
            ("crates/app/src/lib.rs", "mod a;\nmod b;\nmod user;\n"),
            ("crates/app/src/a.rs", source.as_str()),
            ("crates/app/src/b.rs", "pub fn f() {}\n"),
            ("crates/app/src/user.rs", call),
        ];
        let gaps = run(&files, false).gaps;
        let modules: BTreeSet<_> = gaps.iter().flat_map(|gap| &gap.subjects).collect();
        let modules: Vec<_> = modules.into_iter().map(String::as_str).collect();
        let expected: &[&str] = if open {
            &["ns.app.a", "ns.app.user"]
        } else {
            &[]
        };
        assert_eq!(modules, expected, "{body} {call}");
    }
}

/// Regression (#3264): trailing `::` inside a repetition group (`$($p::)+ f()`) hides the path
/// prefix from the caller without a build and must keep both macro and caller open.
#[test]
fn a_macro_repetition_with_trailing_colons_leaves_the_macro_and_call_open() {
    for body in ["$($p::)+ f()", "$($p::)* f()"] {
        let source = format!("macro_rules! go {{ ($($p:ident),+) => {{ {body} }}; }}");
        let files = [
            APP_MANIFEST,
            ("crates/app/src/lib.rs", "mod a;\nmod b;\nmod user;\n"),
            ("crates/app/src/a.rs", source.as_str()),
            ("crates/app/src/b.rs", "pub fn f() {}\n"),
            ("crates/app/src/user.rs", "fn t() { go!(crate, b); }"),
        ];
        let gaps = run(&files, false).gaps;
        let modules: BTreeSet<_> = gaps.iter().flat_map(|gap| &gap.subjects).collect();
        let modules: Vec<_> = modules.into_iter().map(String::as_str).collect();
        assert_eq!(modules, ["ns.app.a", "ns.app.user"], "{body}");
    }
}

/// Regression (#3264 / #3118): a same-name function `pub fn http() {}` must not hide a
/// written module-suffix path (`crate::y::http::COUNTER`) or an unresolved macro suffix
/// (`crate::y::$m::COUNTER`) when `fill!(http)` is called.
#[test]
fn a_same_name_function_does_not_close_a_macro_module_suffix_gap() {
    let files = [
        APP_MANIFEST,
        ("crates/app/src/lib.rs", "mod a;\nmod y;\n"),
        (
            "crates/app/src/a.rs",
            "pub fn http() {}\nmacro_rules! fill { ($m:ident) => { let _ = crate::y::$m::COUNTER; }; }\nfn run() { fill!(http); }\n",
        ),
        (
            "crates/app/src/y.rs",
            "pub mod http { pub const COUNTER: u8 = 1; }\n",
        ),
    ];
    let found = run(&files, false);
    assert!(
        !found.gaps.is_empty(),
        "same-name fn http() must not close the unresolved suffix gap for crate::y::$m::COUNTER"
    );
}

/// Exact original false-PASS counterexample (#3264): `y.rs` defines `pub fn http() {}` alongside
/// `fill!(http)` (`pub use crate::$name;`). `module_edges.rs` must not let `fn http()` suppress
/// the unread-export gap for `crate::y::http::COUNTER` in `cli.rs`.
#[test]
fn a_same_name_function_does_not_mask_literal_http_macro_suffix() {
    let files = [
        APP_MANIFEST,
        (
            "crates/app/src/lib.rs",
            "#[macro_use] pub mod mac;\npub mod cli;\npub mod http;\npub mod y;\n",
        ),
        (
            "crates/app/src/mac.rs",
            "macro_rules! fill { ($name:ident) => { pub use crate::$name; }; }\n",
        ),
        ("crates/app/src/y.rs", "pub fn http() {}\nfill!(http);\n"),
        ("crates/app/src/http.rs", "pub static COUNTER: u8 = 1;\n"),
        (
            "crates/app/src/cli.rs",
            "pub fn f() -> u8 { crate::y::http::COUNTER }\n",
        ),
    ];
    let found = run(&files, false);
    let cli_gaps: Vec<_> = found
        .gaps
        .iter()
        .filter(|gap| gap.subjects.iter().any(|s| s == "ns.app.cli"))
        .map(|gap| gap.title.as_str())
        .collect();
    assert!(
        !cli_gaps.is_empty(),
        "pub fn http() {{}} must not suppress the unread-export gap on ns.app.cli for crate::y::http::COUNTER; gaps={:?}",
        found.gaps
    );
}

/// Namespace separation (#3264): non-module declarations (struct-associated const, enum,
/// type alias) must not occupy `module_counts`, whereas module/use/reexport bindings stay
/// conservative so unresolved macro suffixes remain visible without a handwritten resolver.
#[test]
fn non_module_items_do_not_hide_macro_module_suffix_gaps_and_use_stays_conservative() {
    for (label, decl, expect_gap) in [
        (
            "struct_assoc_const",
            "pub struct http; impl http { pub const COUNTER: u8 = 1; }",
            true,
        ),
        ("enum_member", "pub enum http { COUNTER }", true),
        ("type_alias", "pub type http = u8;", true),
        ("imported_module", "use crate::http;", true),
        ("imported_function", "use crate::other::http;", true),
        ("reexport", "pub use crate::http;", true),
    ] {
        let y_src = format!("{decl}\nfill!(http);\n");
        let files = [
            APP_MANIFEST,
            (
                "crates/app/src/lib.rs",
                "#[macro_use] pub mod mac;\npub mod cli;\npub mod http;\npub mod other;\npub mod y;\n",
            ),
            (
                "crates/app/src/mac.rs",
                "macro_rules! fill { ($name:ident) => { pub use crate::$name; }; }\n",
            ),
            ("crates/app/src/y.rs", y_src.as_str()),
            ("crates/app/src/http.rs", "pub static COUNTER: u8 = 1;\n"),
            ("crates/app/src/other.rs", "pub fn http() {}\n"),
            (
                "crates/app/src/cli.rs",
                "pub fn f() -> u8 { crate::y::http::COUNTER }\n",
            ),
        ];
        let found = run(&files, false);
        let has_cli_gap = found
            .gaps
            .iter()
            .any(|gap| gap.subjects.iter().any(|s| s == "ns.app.cli"));
        assert_eq!(
            has_cli_gap, expect_gap,
            "case={label} unexpected cli gap state; gaps={:?}",
            found.gaps
        );
    }
}

/// Regression (#3264): a suffix path whose final segment happens to match a non-module binding
/// (`crate::y::http::http` beside `pub fn http() {}`) must not mask the unread-export gap,
/// while the direct leaf `crate::y::http` is still masked.
#[test]
fn a_same_name_suffix_does_not_mask_unread_export_but_direct_leaf_does() {
    for (label, cli_src, expect_gap) in [
        ("suffix", "pub fn f() { crate::y::http::http(); }\n", true),
        ("leaf", "pub fn f() { crate::y::http(); }\n", false),
    ] {
        let files = [
            APP_MANIFEST,
            (
                "crates/app/src/lib.rs",
                "#[macro_use] pub mod mac;\npub mod cli;\npub mod http;\npub mod y;\n",
            ),
            (
                "crates/app/src/mac.rs",
                "macro_rules! fill { ($name:ident) => { pub use crate::$name; }; }\n",
            ),
            ("crates/app/src/y.rs", "pub fn http() {}\nfill!(http);\n"),
            ("crates/app/src/http.rs", "pub fn http() {}\n"),
            ("crates/app/src/cli.rs", cli_src),
        ];
        let found = run(&files, false);
        let has_unread = found.gaps.iter().any(|gap| {
            gap.subjects.iter().any(|s| s == "ns.app.cli")
                && gap.title.starts_with("Unread export in ")
        });
        assert_eq!(
            has_unread, expect_gap,
            "case={label} unexpected unread-export gap; gaps={:?}",
            found.gaps
        );
    }
}

/// `include` in `src/engine/contract/src/limit.rs` is a field, no call of `include!`.
#[test]
fn only_a_call_of_include_in_macro_tokens_opens_a_file() {
    for (call, open) in [
        (
            "record!(pub(crate), FileSource { include: Vec<String>, });",
            false,
        ),
        ("wrap! { include!(\"b.rs\"); }", true),
        ("macro_rules! open { () => { include!(\"b.rs\"); }; }", true),
    ] {
        let files = [
            APP_MANIFEST,
            ("crates/app/src/lib.rs", "mod a;\n"),
            ("crates/app/src/a.rs", call),
        ];
        let gaps = run(&files, false).gaps;
        assert_eq!(gaps.len(), usize::from(open), "{call}");
    }
}

#[test]
fn a_path_in_a_serde_string_of_a_macro_body_is_an_edge_of_its_module() {
    let files = [
        (
            "crates/app/src/lib.rs",
            "mod macros;\nmod user;\nmod util;\n",
        ),
        (
            "crates/app/src/macros.rs",
            "macro_rules! row { () => { #[serde(default = \"crate::util::make\")] struct S; \
             let _kind = \"crate::user::text\"; }; }",
        ),
        ("crates/app/src/util.rs", "pub fn make() {}"),
        ("crates/app/src/user.rs", "row!();"),
    ];
    let found = module_edges(&files);
    let pairs: Vec<(&str, &str)> = found.iter().map(|r| (r.1.as_str(), r.2.as_str())).collect();
    assert_eq!(pairs, [("ns.app.macros", "ns.app.util")]);
}

#[test]
fn a_relative_path_in_a_macro_body_starts_at_the_module_that_writes_it() {
    let files = [
        ("crates/app/src/lib.rs", "mod a;\nmod b;\nmod user;\n"),
        (
            "crates/app/src/a.rs",
            "macro_rules! m { () => { super::b::f() }; }",
        ),
        ("crates/app/src/b.rs", "macro_rules! twice { () => {}; }"),
        (
            "crates/app/src/user.rs",
            "macro_rules! twice { () => {}; }\nfn t() { twice!(); }",
        ),
    ];
    assert_eq!(gap_titles(&files), Vec::<String>::new());
    let found = module_edges(&files);
    let pairs: Vec<(&str, &str)> = found.iter().map(|r| (r.1.as_str(), r.2.as_str())).collect();
    assert_eq!(pairs, [("ns.app.a", "ns.app.b")]);
}

#[test]
fn a_path_into_another_crate_of_the_workspace_names_the_deepest_module() {
    let facts = run(
        &[
            ("crates/Cargo.toml", WORKSPACE),
            ("crates/base/Cargo.toml", BASE),
            ("crates/base/src/lib.rs", "pub mod deep;"),
            ("crates/base/src/deep.rs", "pub fn f() {}"),
            ("crates/app/Cargo.toml", APP),
            ("crates/app/src/lib.rs", "fn t() { base::deep::f(); }"),
        ],
        false,
    );
    let targets: Vec<&str> = facts
        .imports
        .iter()
        .filter(|record| !is_declared(record))
        .map(|record| record.payload().data().target_module.as_str())
        .collect();
    assert_eq!(targets, ["ns.base_crate.deep"]);
}

fn gap_titles(files: &[(&str, &str)]) -> Vec<String> {
    let mut all = vec![APP_MANIFEST];
    all.extend_from_slice(files);
    let facts = run(&all, false);
    facts.gaps.iter().map(|g| g.title.clone()).collect()
}

const LOCAL_MACROS: &str =
    "fn one() {\n    macro_rules! m { () => { crate::b::f() }; }\n    m!();\n}\n\
    fn two() {\n    macro_rules! m { () => { crate::c::f() }; }\n    m!();\n}\n";

#[test]
fn a_macro_of_a_function_body_is_scoped_to_that_body_and_its_path_is_an_edge() {
    let files = [
        ("crates/app/src/lib.rs", "mod a;\nmod b;\nmod c;\n"),
        ("crates/app/src/a.rs", LOCAL_MACROS),
        ("crates/app/src/b.rs", "pub fn f() {}"),
        ("crates/app/src/c.rs", "pub fn f() {}"),
    ];
    assert_eq!(gap_titles(&files), Vec::<String>::new());
    let found = module_edges(&files);
    for target in ["ns.app.b", "ns.app.c"] {
        let edge = |r: &&Row| r.0 == "import" && r.1 == "ns.app.a" && r.2 == target;
        assert_eq!(found.iter().filter(edge).count(), 1, "{target}: {found:?}");
    }
}

/// The route of each record into another module (AD-604): its true hops, and whether each step
/// is proven to the definition.
fn routes(files: &[(&str, &str)]) -> Vec<(String, Vec<String>, Option<bool>)> {
    let mut all = vec![APP_MANIFEST];
    all.extend_from_slice(files);
    let facts = run(&all, false);
    let mut found: Vec<_> = facts
        .imports
        .iter()
        .map(|record| record.payload().data())
        .filter(|data| data.source_module.as_str() == "ns.app.a")
        .map(|data| {
            let symbol = data.symbol.clone().unwrap_or_default();
            let hops = data.reexport_chain.clone().unwrap_or_default();
            (symbol, hops, data.route_complete)
        })
        .collect();
    found.sort();
    found
}

#[test]
fn a_route_follows_each_reexport_and_ends_at_a_macro_that_writes_no_import() {
    let made = "macro_rules! def {\n    ($n:ident) => {\n        pub struct $n;\n        impl $n {\n            fn f() { use std::fmt; }\n        }\n    };\n}\ndef!(Made);\n";
    let passed = "macro_rules! pass {\n    ($p:path) => {\n        $(pub use $p;)?\n    };\n}\npass!(crate::c::Shape);\n";
    let files = [
        (
            "crates/app/src/lib.rs",
            "mod a;\nmod b;\nmod c;\nmod d;\nmod e;\npub use b::Shape;\n",
        ),
        ("crates/app/src/b.rs", "pub use crate::c::Shape;\n"),
        ("crates/app/src/c.rs", "pub struct Shape;\n"),
        ("crates/app/src/d.rs", made),
        ("crates/app/src/e.rs", passed),
        (
            "crates/app/src/a.rs",
            "use crate::Shape;\nuse crate::d::Made;\nuse crate::e::Shape as Other;\nuse crate::c::*;\npub fn f(_: Shape, _: Made, _: Other) {}\n",
        ),
    ];
    let hops = |names: &[&str]| names.iter().map(|n| format!("ns.app{n}")).collect();
    // No file declares the name that a macro gives, so its route is not complete (AD-608).
    assert_eq!(
        routes(&files),
        [
            ("*".to_owned(), Vec::new(), None),
            ("Made".to_owned(), hops(&[".d.Made"]), Some(false)),
            (
                "Shape".to_owned(),
                hops(&[".Shape", ".b.Shape", ".c.Shape"]),
                Some(true)
            ),
            ("Shape".to_owned(), hops(&[".e.Shape"]), Some(false)),
        ]
    );
}

#[test]
fn a_declaration_of_a_child_module_is_no_name_of_its_parent() {
    // AD-614: `Shape` is declared once in `a` and once in its inline module `tests`. The path in
    // `a` resolves by the leaf of `a`; before, the count of the whole file made it UNKNOWN.
    let files = [
        ("crates/app/src/lib.rs", "mod a;\nmod c;\n"),
        ("crates/app/src/c.rs", "pub enum Shape {\n    Round,\n}\n"),
        (
            "crates/app/src/a.rs",
            "use crate::c::Shape;\npub fn f() -> Shape {\n    Shape::Round\n}\nmod tests {\n    use crate::c::Shape;\n    fn g() -> Shape {\n        Shape::Round\n    }\n}\n",
        ),
    ];
    // One record for each distinct path of a file: the leaf and the path `Shape::Round`.
    let shape = Some("Shape".to_owned());
    assert_eq!(
        module_edges(&files),
        [
            (
                "import",
                "ns.app.a".to_owned(),
                "ns.app.c".to_owned(),
                shape.clone(),
                None,
                0
            ),
            (
                "import",
                "ns.app.a".to_owned(),
                "ns.app.c".to_owned(),
                shape.clone(),
                shape,
                0
            ),
        ]
    );
}

/// The targets of the written imports of `a` (#3118).
fn written(lib: &str, a: &str) -> Vec<String> {
    let files = [
        APP_MANIFEST,
        ("crates/app/src/lib.rs", lib),
        ("crates/app/src/a.rs", a),
        (
            "crates/app/src/b.rs",
            "use crate::c::own;\npub use crate::c as alias;\npub fn make() { own() }\npub mod deep { pub fn d() {} }\n",
        ),
        ("crates/app/src/c.rs", "pub fn own() {}\n"),
    ];
    let mut targets: Vec<_> = run(&files, false)
        .imports
        .iter()
        .map(|record| record.payload().data())
        .filter(|data| data.source_module.as_str() == "ns.app.a")
        .filter(|data| data.written_binding == Some(true))
        .map(|data| data.target_module.as_str().to_owned())
        .collect();
    targets.sort();
    targets
}

#[test]
fn each_written_path_is_a_written_edge_to_the_module_that_it_names() {
    const LIB: &str = "mod a;\nmod b;\nmod c;\n";
    for path in [
        "use crate::b::make;\n",
        "use crate::b::{self as x};\n",
        "use crate::b::*;\n",
        "pub use crate::b::make;\n",
        "pub(crate) use crate::b::*;\n",
        "fn f() { super::b::make() }\n",
        "fn f() { self::super::b::deep::d() }\n",
        "mod i { fn f() { super::super::b::make() } }\n",
        // The parent provides an imported name, as the compiler says (#3121).
        "fn f() { crate::b::own() }\n",
        "fn f() { let _ = vec![crate::b::make()]; }\n",
        "fn f() { println!(\"{:?}\", crate::b::make()); }\n",
        "macro_rules! take { ($arg:expr) => { $arg } }\nfn f() { take!(crate::b::make()); }\n",
        "macro_rules! take { ($arg:item) => { $arg } }\ntake!(use crate::b::make as from_b);\n",
        "macro_rules! m { () => { crate::b::make() } }\nfn f() { m!() }\n",
        // A known limit: `stringify!` drops the path, and the edge stays.
        "fn f() { stringify!(crate::b::make()); }\n",
        // A `cfg` keeps the written declaration.
        "#[cfg(x)]\nuse crate::b::make;\n",
        "#[cfg(x)]\nfn f() { let _ = vec![crate::b::make()]; }\n",
    ] {
        assert_eq!(written(LIB, path), ["ns.app.b"], "{path}");
    }
    for path in [
        "fn f() { println!(\"crate::b::make()\"); }\n",
        "fn f() { println!(\"ok\" /* crate::b::make() */); }\n",
        "fn f() { stringify!(crate : : b : : make()); }\n",
        "macro_rules! m { (crate::b::make()) => { () } }\n",
        "fn f() { mod b { pub fn make() {} } b::make(); }\n",
        "fn f() { mod b { pub fn make() {} } let _ = vec![b::make()]; }\n",
    ] {
        assert_eq!(written(LIB, path), [""; 0], "{path}");
    }
    for lib in [
        "#[cfg(x)]\nmod a;\nmod b;\nmod c;\n",
        "mod a;\n#[cfg(x)]\nmod b;\nmod c;\n",
    ] {
        assert_eq!(written(lib, "use crate::b::make;\n"), ["ns.app.b"], "{lib}");
    }
}

#[test]
fn two_imports_of_one_name_are_edges_and_a_path_through_them_is_open() {
    const LIB: &str = "mod a;\nmod b;\nmod c;\n";
    // Only the two `use` items. The path `sys::own` can name each module.
    let both = ["ns.app.b", "ns.app.c"];
    for path in [
        "#[cfg(x)]\nuse crate::b as sys;\n#[cfg(not(x))]\nuse crate::c as sys;\nfn f() { sys::own(); }\n",
        "mod i {\n#[cfg(x)]\nuse crate::b as sys;\n#[cfg(not(x))]\nuse crate::c as sys;\nfn f() { sys::own(); }\n}\n",
    ] {
        assert_eq!(written(LIB, path), both, "{path}");
    }
}

#[test]
fn a_path_through_two_modules_of_another_crate_is_open_for_each_of_them() {
    let source = "#[cfg(x)] use base::one as io;\n#[cfg(not(x))] use base::two as io;\nfn t() { io::deep::f(); }";
    let facts = run(
        &[
            ("crates/Cargo.toml", WORKSPACE),
            ("crates/base/Cargo.toml", BASE),
            ("crates/base/src/lib.rs", "pub mod one; pub mod two;"),
            ("crates/base/src/one.rs", "pub mod deep;"),
            ("crates/base/src/two.rs", "pub mod deep;"),
            ("crates/base/src/one/deep.rs", "pub fn f() {}"),
            ("crates/base/src/two/deep.rs", "pub fn f() {}"),
            ("crates/app/Cargo.toml", APP),
            ("crates/app/src/lib.rs", source),
        ],
        false,
    );
    let imports = facts.imports.iter().filter(|record| !is_declared(record));
    let targets: BTreeSet<_> = imports
        .map(|record| record.payload().data().target_module.as_str())
        .collect();
    let uses = BTreeSet::from(["ns.base_crate.one", "ns.base_crate.two"]);
    assert_eq!(targets, uses);
    for side in uses {
        let target = format!("it can name {side}.deep");
        assert!(facts.gaps.iter().any(|gap| gap.title.ends_with(&target)));
    }
}

fn reexporting(a: &'static str) -> [(&'static str, &'static str); 12] {
    [
            (
                "crates/Cargo.toml",
                "[workspace]\nmembers = [\"app\", \"base\"]\n",
            ),
            (
                "crates/app/Cargo.toml",
                "[package]\nname = \"app\"\nedition = \"2021\"\n[dependencies]\nbase = { path = \"../base\" }\n",
            ),
            (
                "crates/app/src/lib.rs",
                "mod a;\nmod facade;\nmod hub;\nmod hidden;\nmod outer;\n",
            ),
            ("crates/app/src/a.rs", a),
            (
                "crates/app/src/facade.rs",
                "pub use crate::hub::Thing;\npub use crate::hub as web;\npub use crate::hub::door::Deep;\n",
            ),
            (
                "crates/app/src/hub.rs",
                "pub use crate::hidden::Thing;\npub use crate::hidden as door;\n",
            ),
            (
                "crates/app/src/hidden.rs",
                "pub struct Thing;\npub struct Deep;\npub fn own() {}\n",
            ),
            ("crates/app/src/outer.rs", "pub use crate::facade::*;\npub mod inner { pub fn f() {} }\n"),
            (
                "crates/base/Cargo.toml",
                "[package]\nname = \"base\"\nedition = \"2021\"\n",
            ),
            (
                "crates/base/src/lib.rs",
                "pub mod facade;\npub mod hidden;\n",
            ),
            (
                "crates/base/src/facade.rs",
                "pub use crate::hidden::Thing;\npub use crate::hidden as web;\n",
            ),
            (
                "crates/base/src/hidden.rs",
                "pub struct Thing;\npub fn own() {}\n",
            ),
    ]
}

/// A module that the path writes is a direct use. A module that only a re-export passes through is
/// none (owner, 26 December 2026). The end of a re-exported module path stays an edge (AD-772).
#[test]
fn a_path_names_the_module_that_it_writes_and_no_module_between_reexports() {
    const FACADE: &[&str] = &["ns.app.facade"];
    const BASE: &[&str] = &["ns.base.facade"];
    for (a, expected) in [
        ("fn f(_: crate::facade::Thing) {}\n", FACADE),
        ("use crate::facade::Thing;\nfn f(_: Thing) {}\n", FACADE),
        ("use crate::facade::*;\nfn f(_: Thing) {}\n", FACADE),
        (
            "use crate::facade::*;\nfn f() { let _ = Deep::new; }\n",
            FACADE,
        ),
        ("fn f(_: base::facade::Thing) {}\n", BASE),
        ("use base::facade::*;\nfn f(_: Thing) {}\n", BASE),
        (
            "use crate::facade::Thing;\nfn f() { let _ = Thing::new; }\n",
            FACADE,
        ),
        (
            "use crate::facade::*;\nfn f() { let _ = Thing::new; }\n",
            FACADE,
        ),
        (
            "use base::facade::*;\nfn f() { let _ = Thing::new; }\n",
            BASE,
        ),
        // Two globs: `outer` re-exports `facade`.
        (
            "use crate::outer::*;\nfn f() { let _ = Thing::new; }\n",
            &["ns.app.outer"],
        ),
        (
            "use crate::facade::*;\nfn f() { web::own() }\n",
            &["ns.app.facade", "ns.app.hub"],
        ),
        (
            "fn f() { base::facade::web::own() }\n",
            &["ns.base.facade", "ns.base.hidden"],
        ),
        (
            "fn f() { crate::hub::door::own() }\n",
            &["ns.app.hidden", "ns.app.hub"],
        ),
        (
            "use crate::hub::door::own;\n",
            &["ns.app.hidden", "ns.app.hub"],
        ),
        (
            "use crate::hub as h;\nfn f() { h::door::own() }\n",
            &["ns.app.hidden", "ns.app.hub"],
        ),
        (
            "use crate::*;\nfn f() { hub::door::own() }\n",
            &["ns.app", "ns.app.hidden", "ns.app.hub"],
        ),
        // `hub` is between two re-exports: the path does not write it.
        (
            "fn f() { crate::facade::web::door::own() }\n",
            &["ns.app.facade", "ns.app.hidden"],
        ),
        ("fn f() { crate::outer::inner::f() }\n", &["ns.app.outer"]),
    ] {
        let mut targets: Vec<_> = run(&reexporting(a), false)
            .imports
            .iter()
            .map(|record| record.payload().data())
            .filter(|data| data.source_module.as_str() == "ns.app.a")
            .map(|data| data.target_module.as_str().to_owned())
            .collect();
        targets.sort();
        targets.dedup();
        assert_eq!(targets, expected, "{a}");
    }
}

#[test]
fn cross_crate_module_level_import_flag_distinguishes_use_from_path() {
    let flags = |a: &'static str| -> Vec<bool> {
        run(&reexporting(a), false)
            .imports
            .iter()
            .map(|record| record.payload().data())
            .filter(|data| {
                data.source_module.as_str() == "ns.app.a"
                    && data.target_module.as_str().starts_with("ns.base")
            })
            .map(|data| data.module_level_import)
            .collect()
    };
    assert_eq!(flags("use base::facade::Thing;\n"), vec![true]);
    assert_eq!(
        flags("pub fn f() { let _ = base::facade::Thing::new; }\n"),
        vec![false]
    );
}

/// Regression (#3263): an earlier `Via::Path` of the same path must not suppress a later
/// module-level `use` (both intra-crate and cross-crate).
#[test]
fn earlier_path_does_not_suppress_later_module_level_use() {
    let intra = [
        APP_MANIFEST,
        ("crates/app/src/lib.rs", "mod a;\nmod b;\n"),
        ("crates/app/src/b.rs", "pub fn make() {}\n"),
        (
            "crates/app/src/a.rs",
            "#[cfg(windows)] pub fn f() { crate::b::make(); }\n#[cfg(windows)] mod other { use crate::b::make; }\n",
        ),
    ];
    let intra_flags: Vec<bool> = run(&intra, false)
        .imports
        .iter()
        .map(|record| record.payload().data())
        .filter(|data| {
            data.source_module.as_str() == "ns.app.a" && data.target_module.as_str() == "ns.app.b"
        })
        .map(|data| data.module_level_import)
        .collect();
    assert_eq!(intra_flags, [false, true]);

    let cross_a = "#[cfg(windows)] pub fn f() { base::hidden::own(); }\n#[cfg(windows)] mod other { use base::hidden::own; }\n";
    let cross_flags: Vec<bool> = run(&reexporting(cross_a), false)
        .imports
        .iter()
        .map(|record| record.payload().data())
        .filter(|data| {
            data.source_module.as_str() == "ns.app.a"
                && data.target_module.as_str() == "ns.base.hidden"
        })
        .map(|data| data.module_level_import)
        .collect();
    assert_eq!(cross_flags, [false, true]);
}

/// Regression (#3263): `written_module` preserves `module_level_import` on facade hops of a
/// module-level `use` without marking the facade hop as a re-export or binding.
#[test]
fn written_module_preserves_module_level_import_on_facade_use() {
    for (a, facade_target) in [
        (
            "#[cfg(windows)]\nuse crate::hub::door::own;\n",
            "ns.app.hub",
        ),
        (
            "#[cfg(windows)]\nuse base::facade::web::own;\n",
            "ns.base.facade",
        ),
    ] {
        let facade_records: Vec<_> = run(&reexporting(a), false)
            .imports
            .into_iter()
            .filter(|record| {
                let data = record.payload().data();
                data.source_module.as_str() == "ns.app.a"
                    && data.target_module.as_str() == facade_target
            })
            .collect();
        assert_eq!(facade_records.len(), 1, "{a}");
        let data = facade_records[0].payload().data();
        assert!(data.module_level_import, "{a}");
        assert!(!data.reexport, "{a}");
        assert!(data.binding.is_none(), "{a}");
    }
}
