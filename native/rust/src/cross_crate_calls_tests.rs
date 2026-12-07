// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_facts::data::CallData;
use archkeel_facts::vocab::Status;
use archkeel_facts::CallFact;

use crate::collect::tests::run;

const BASE_LIB: &str = "pub mod m { pub fn f() {} pub fn g() {} }\npub use m::g as reexported;\n";
const APP_LIB: &str = r"
    use base::m::g;
    fn caller() {
        base::m::f();
        g();
        base::m::missing();
        base::reexported();
        serde::to_string();
    }
";

fn calls(files: &[(&str, &str)]) -> Vec<CallData> {
    run(files, false)
        .calls
        .iter()
        .filter_map(|row| match &row.data {
            CallFact::Calls(call) => Some(call.clone()),
            _ => None,
        })
        .collect()
}

fn app(extra: &str) -> String {
    format!("[package]\nname = \"app\"\n[dependencies]\nbase = {{ path = \"../base\" }}\nserde = \"1\"\n{extra}")
}

fn status<'a>(found: &'a [CallData], expression: &str) -> &'a CallData {
    found
        .iter()
        .find(|call| call.expression == expression)
        .expect("the call is in the reply")
}

/// A call through a dependency that the manifest names reaches the function of that library.
#[test]
fn a_manifest_dependency_names_the_function_of_another_crate() {
    let found = calls(&[
        ("crates/base/Cargo.toml", "[package]\nname = \"base\"\n"),
        ("crates/base/src/lib.rs", BASE_LIB),
        ("crates/app/Cargo.toml", &app("")),
        ("crates/app/src/lib.rs", APP_LIB),
    ]);
    for expression in ["base::m::f", "g"] {
        let call = status(&found, expression);
        assert_eq!(call.status, Status::Resolved, "{call:#?}");
        assert!(call.target_evidence_ids.is_some());
    }
    assert_eq!(status(&found, "base::m::f").targets, ["ns.base.m.f"]);
    assert_eq!(status(&found, "g").targets, ["ns.base.m.g"]);
    // Negative: no such function, a re-export that no definition site holds, a registry crate.
    for expression in ["base::m::missing", "base::reexported", "serde::to_string"] {
        let call = status(&found, expression);
        assert_eq!(call.status, Status::Unresolved, "{call:#?}");
        assert!(call.targets.is_empty());
    }
}

/// Two crates that share a package name name no crate: the call stays unresolved.
#[test]
fn an_ambiguous_crate_name_stays_unresolved() {
    let found = calls(&[
        ("crates/base/Cargo.toml", "[package]\nname = \"base\"\n"),
        ("crates/base/src/lib.rs", BASE_LIB),
        (
            "crates/other/base/Cargo.toml",
            "[package]\nname = \"base\"\n",
        ),
        ("crates/other/base/src/lib.rs", BASE_LIB),
        ("crates/app/Cargo.toml", &app("")),
        ("crates/app/src/lib.rs", APP_LIB),
    ]);
    for expression in ["base::m::f", "g"] {
        let call = status(&found, expression);
        assert_eq!(call.status, Status::Unresolved, "{call:#?}");
        assert!(call.targets.is_empty());
    }
}

/// A binary crate publishes no function to another crate.
#[test]
fn a_crate_without_a_library_is_no_target() {
    let found = calls(&[
        ("crates/base/Cargo.toml", "[package]\nname = \"base\"\n"),
        ("crates/base/src/main.rs", BASE_LIB),
        ("crates/app/Cargo.toml", &app("")),
        ("crates/app/src/lib.rs", APP_LIB),
    ]);
    assert_eq!(status(&found, "base::m::f").status, Status::Unresolved);
}

const BASE_PACKAGE: &str = "[package]\nname = \"base\"\n";
const FUNCTION: &str = "pub fn f() {}\n";

fn caller(source: &str, base: &str) -> Vec<CallData> {
    calls(&[
        ("crates/base/Cargo.toml", BASE_PACKAGE),
        ("crates/base/src/lib.rs", FUNCTION),
        ("crates/app/Cargo.toml", &app_with(base)),
        ("crates/app/src/lib.rs", source),
        (
            "crates/app/src/local.rs",
            "pub mod base { pub fn f() {} }\n",
        ),
    ])
}

fn app_with(dependency: &str) -> String {
    format!("[package]\nname = \"app\"\n[dependencies]\n{dependency}\n")
}

const NEAR: &str = "base = { path = \"../base\" }";

/// Codex finding 1: a glob import can bind the name `base` to a local module. Rust then calls
/// the local function, and the dependency is not the callee.
#[test]
fn a_glob_import_can_hide_the_dependency_and_leaves_the_call_unresolved() {
    let source = "mod local;\nuse local::*;\nfn caller() { base::f(); }\n";
    let found = caller(source, NEAR);
    let call = status(&found, "base::f");
    assert_eq!(call.status, Status::Unresolved, "{call:#?}");
    // The same call without the glob resolves: the glob is the only difference.
    let plain = caller("fn caller() { base::f(); }\n", NEAR);
    assert_eq!(status(&plain, "base::f").status, Status::Resolved);
}

/// Codex finding 3: a macro in item position can generate `mod base`.
#[test]
fn a_module_macro_can_hide_the_dependency_and_leaves_the_call_unresolved() {
    let source = "macro_rules! local { () => { mod base { pub fn f() {} } }; }\n\
                  local!();\nfn caller() { base::f(); }\n";
    let call = caller(source, NEAR);
    assert_eq!(status(&call, "base::f").status, Status::Unresolved);
    // The same macro in statement place binds the name inside the function.
    let body = "macro_rules! local { () => { mod base { pub fn f() {} } }; }\n\
                fn caller() { local!(); base::f(); }\n";
    let found = caller(body, NEAR);
    assert_eq!(status(&found, "base::f").status, Status::Unresolved);
}

/// Codex finding 2: the dependency path leaves the scan roots, and an unrelated scanned package
/// has the same name. Cargo uses the outside directory, so the scanned one is not the callee.
#[test]
fn a_dependency_directory_that_is_not_the_scanned_library_leaves_the_call_unresolved() {
    let source = "fn caller() { base::f(); }\n";
    let found = caller(source, "base = { path = \"../../external/base\" }");
    assert_eq!(status(&found, "base::f").status, Status::Unresolved);
    // A path that names the scanned directory in another spelling still resolves.
    let spelled = caller(source, "base = { path = \"../app/../base\" }");
    assert_eq!(status(&spelled, "base::f").status, Status::Resolved);
    // A registry entry with the same name is no path dependency.
    let registry = caller(source, "base = \"1\"");
    assert_eq!(status(&registry, "base::f").status, Status::Unresolved);
}

/// An inherited `workspace = true` path is relative to the workspace manifest, not to the crate.
#[test]
fn an_inherited_dependency_path_is_read_from_the_workspace_manifest() {
    let run_with = |shared: &str| {
        calls(&[
            (
                "crates/Cargo.toml",
                &format!("[workspace]\nmembers = [\"base\", \"app\"]\n[workspace.dependencies]\n{shared}\n"),
            ),
            ("crates/base/Cargo.toml", BASE_PACKAGE),
            ("crates/base/src/lib.rs", FUNCTION),
            ("crates/app/Cargo.toml", &app_with("base = { workspace = true }")),
            ("crates/app/src/lib.rs", "fn caller() { base::f(); }\n"),
        ])
    };
    let inside = run_with("base = { path = \"base\" }");
    assert_eq!(status(&inside, "base::f").status, Status::Resolved);
    let outside = run_with("base = { path = \"../external/base\" }");
    assert_eq!(status(&outside, "base::f").status, Status::Unresolved);
}

/// Review F1: a local `macro_rules!` with the name of a silent `std` macro shadows it and can
/// generate the module `base`; a `use` of that name does the same.
#[test]
fn a_local_macro_that_takes_the_name_of_a_std_macro_can_hide_the_dependency() {
    // The macro runs in item position: its items are in the module of the caller.
    let defined = "macro_rules! println { () => { mod base { pub fn f() {} } }; }\n\
                   println!();\nfn caller() { base::f(); }\n";
    let found = caller(defined, NEAR);
    assert_eq!(status(&found, "base::f").status, Status::Unresolved);
    let imported = "mod local;\nuse local::println;\nprintln!();\nfn caller() { base::f(); }\n";
    let found = caller(imported, NEAR);
    assert_eq!(status(&found, "base::f").status, Status::Unresolved);
    // The same call with no local macro resolves: the redefinition is the only difference.
    let plain = caller("fn caller() { base::f(); }\n", NEAR);
    assert_eq!(status(&plain, "base::f").status, Status::Resolved);
}

/// Review F3: a derive or attribute that the scan does not know can add items to the module.
#[test]
fn an_unknown_derive_or_attribute_can_hide_the_dependency() {
    let derive = "#[derive(Unknown)]\nstruct S;\nfn caller() { base::f(); }\n";
    let found = caller(derive, NEAR);
    assert_eq!(status(&found, "base::f").status, Status::Unresolved);
    let attribute = "#[unknown_attribute]\nfn other() {}\nfn caller() { base::f(); }\n";
    assert_eq!(
        status(&caller(attribute, NEAR), "base::f").status,
        Status::Unresolved
    );
}

/// Review F4: each withheld target says why, and none says the generic false reason.
#[test]
fn a_withheld_target_names_its_real_reason() {
    let reason = |source: &str, base: &str| {
        let found = caller(source, base);
        status(&found, "base::f").reason.clone().unwrap_or_default()
    };
    let glob = reason(
        "mod local;\nuse local::*;\nfn caller() { base::f(); }\n",
        NEAR,
    );
    assert!(glob.contains("glob import"), "{glob}");
    let mac = reason(
        "macro_rules! m { () => {}; }\nm!();\nfn caller() { base::f(); }\n",
        NEAR,
    );
    assert!(mac.contains("macro"), "{mac}");
    let outside = reason(
        "fn caller() { base::f(); }\n",
        "base = { path = \"../../external/base\" }",
    );
    assert!(outside.contains("directory"), "{outside}");
    // A function that the library does not hold keeps the plain reason.
    let found = caller("fn caller() { base::g(); }\n", NEAR);
    let missing = status(&found, "base::g").reason.clone().unwrap_or_default();
    assert!(
        missing.contains("does not name one unconditional function"),
        "{missing}"
    );
}

/// The library at the snapshot root is a valid target: `path = ".."` from a crate below it.
#[test]
fn a_library_at_the_snapshot_root_is_a_target() {
    use archkeel_snapshot::test_tree::Tree;
    let root = Tree::new(&[
        ("Cargo.toml", BASE_PACKAGE),
        ("src/lib.rs", FUNCTION),
        ("app/Cargo.toml", &app_with("base = { path = \"..\" }")),
        ("app/src/lib.rs", "fn caller() { base::f(); }\n"),
    ]);
    let found = calls_of(&root, ".");
    assert_eq!(
        status(&found, "base::f").status,
        Status::Resolved,
        "{found:#?}"
    );
    assert_eq!(status(&found, "base::f").targets, ["ns.base.f"]);
}

/// A rename (`package =`) resolves through the manifest and the directory, never through the name
/// that source writes: the same key with another directory stays unresolved.
#[test]
fn a_renamed_dependency_resolves_only_through_its_directory() {
    let source = "fn caller() { renamed::f(); }\n";
    let near = caller(
        source,
        "renamed = { path = \"../base\", package = \"base\" }",
    );
    assert_eq!(status(&near, "renamed::f").status, Status::Resolved);
    let far = caller(
        source,
        "renamed = { path = \"../../external/base\", package = \"base\" }",
    );
    assert_eq!(status(&far, "renamed::f").status, Status::Unresolved);
    // No package of that name exists in the workspace: nothing resolves by the written name.
    let other = caller(
        source,
        "renamed = { path = \"../base\", package = \"other\" }",
    );
    assert_eq!(status(&other, "renamed::f").status, Status::Unresolved);
}

fn calls_of(tree: &archkeel_snapshot::test_tree::Tree, root: &str) -> Vec<CallData> {
    use archkeel_facts::envelope::{Dirty, Profile, Provenance};
    use archkeel_facts::request::{RustRequest, RustSettings, Scope, Snapshot};
    use archkeel_wire::protocol::Version;
    let request = RustRequest {
        protocol_version: Version::V8,
        snapshot: Snapshot {
            root: tree.path(),
            git_head: "a".repeat(40),
            dirty: Dirty::Known(false),
        },
        scope: Scope {
            roots: vec![root.to_owned()],
            namespace: "ns".to_owned(),
            exclude_test_sources: None,
        },
        resolver: RustSettings {},
    };
    let provenance = Provenance::native(Profile::Rust, ("1", "d"), ("1.88.0", "1.88"));
    crate::collect::collect(&request, provenance, None, None, &[])
        .calls
        .iter()
        .filter_map(|row| match &row.data {
            CallFact::Calls(call) => Some(call.clone()),
            _ => None,
        })
        .collect()
}

/// The measurement of the PR text: the calls of a real tree, and how many resolve across crates.
/// `ARCHKEEL_MEASURE_ROOT=<git work tree> cargo test -p archkeel-rust-collector --lib
/// measure_calls_of_a_real_tree -- --ignored --nocapture`.
#[test]
#[ignore = "measurement only: set ARCHKEEL_MEASURE_ROOT"]
fn measure_calls_of_a_real_tree() {
    use archkeel_facts::envelope::{Dirty, Profile, Provenance};
    use archkeel_facts::request::{RustRequest, RustSettings, Scope, Snapshot};
    use archkeel_wire::protocol::Version;
    let root = std::env::var("ARCHKEEL_MEASURE_ROOT").expect("the root of the tree to measure");
    let request = RustRequest {
        protocol_version: Version::V8,
        snapshot: Snapshot {
            root: root.clone(),
            git_head: "a".repeat(40),
            dirty: Dirty::Known(false),
        },
        scope: Scope {
            roots: vec!["native".to_owned()],
            namespace: "ns".to_owned(),
            exclude_test_sources: Some(true),
        },
        resolver: RustSettings {},
    };
    let provenance = Provenance::native(Profile::Rust, ("1", "d"), ("1.88.0", "1.88"));
    let result = crate::collect::collect(&request, provenance, None, None, &[]);
    let (mut total, mut resolved, mut across) = (0, 0, 0);
    let krate = |name: &str| name.split('.').take(2).collect::<Vec<_>>().join(".");
    for row in &result.calls {
        let CallFact::Calls(call) = &row.data else {
            continue;
        };
        total += 1;
        if call.status == Status::Resolved {
            resolved += 1;
            if call.targets.first().map(|target| krate(target)) != Some(krate(&call.source_scope)) {
                across += 1;
            }
        }
    }
    println!("MEASURE root={root} calls={total} resolved={resolved} cross_crate_resolved={across}");
}

const SHADOWING_MACRO: &str = "macro_rules! println { () => { mod base { pub fn f() {} } }; }\n";

/// Re-review B1: the textual scope of a macro crosses files. `#[macro_use] mod macros;` brings a
/// `println` that generates `mod base` into the module of the caller.
#[test]
fn a_silent_name_macro_of_another_file_can_hide_the_dependency() {
    let found = calls(&[
        ("crates/base/Cargo.toml", BASE_PACKAGE),
        ("crates/base/src/lib.rs", FUNCTION),
        ("crates/app/Cargo.toml", &app_with(NEAR)),
        (
            "crates/app/src/lib.rs",
            "#[macro_use]\nmod macros;\nmod app;\n",
        ),
        ("crates/app/src/macros.rs", SHADOWING_MACRO),
        (
            "crates/app/src/app.rs",
            "println!();\nfn caller() { base::f(); }\n",
        ),
    ]);
    let call = status(&found, "base::f");
    assert_eq!(call.status, Status::Unresolved, "{call:#?}");
    // A crate without such a macro keeps its target: the macro is the only difference.
    let clean = calls(&[
        ("crates/base/Cargo.toml", BASE_PACKAGE),
        ("crates/base/src/lib.rs", FUNCTION),
        ("crates/app/Cargo.toml", &app_with(NEAR)),
        ("crates/app/src/lib.rs", "mod app;\n"),
        ("crates/app/src/app.rs", "fn caller() { base::f(); }\n"),
    ]);
    assert_eq!(status(&clean, "base::f").status, Status::Resolved);
}

/// The same through `#[macro_use] extern crate`: a macro of another crate of the workspace.
#[test]
fn a_silent_name_macro_of_an_extern_crate_can_hide_the_dependency() {
    let found = calls(&[
        ("crates/macros/Cargo.toml", "[package]\nname = \"macros\"\n"),
        (
            "crates/macros/src/lib.rs",
            &format!("#[macro_export]\n{SHADOWING_MACRO}"),
        ),
        ("crates/base/Cargo.toml", BASE_PACKAGE),
        ("crates/base/src/lib.rs", FUNCTION),
        (
            "crates/app/Cargo.toml",
            &app_with(&format!("{NEAR}\nmacros = {{ path = \"../macros\" }}")),
        ),
        (
            "crates/app/src/lib.rs",
            "#[macro_use]\nextern crate macros;\nprintln!();\nfn caller() { base::f(); }\n",
        ),
    ]);
    assert_eq!(status(&found, "base::f").status, Status::Unresolved);
}

/// Re-review B2: the same macro in statement position. The call is withheld; the older lexical
/// reason (`scan_calls.rs`, `Body::limit`) and the crate-wide gate both cover it.
#[test]
fn a_silent_name_macro_in_statement_position_withholds_the_call() {
    let source = format!("{SHADOWING_MACRO}fn caller() {{ println!(); base::f(); }}\n");
    let found = caller(&source, NEAR);
    assert_eq!(status(&found, "base::f").status, Status::Unresolved);
}

/// Re-review F3: a derive of a `std` trait and `#[test]` add no module; another derive or a
/// rebound name does.
#[test]
fn std_derives_and_test_markers_hide_nothing() {
    let std = "#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]\n\
               struct S;\n#[test]\nfn marker() {}\nfn caller() { base::f(); }\n";
    let found = caller(std, NEAR);
    let call = status(&found, "base::f");
    assert_eq!(call.status, Status::Resolved, "{:?}", call.reason);
    let other = "#[derive(Debug, Serialize)]\nstruct S;\nfn caller() { base::f(); }\n";
    assert_eq!(
        status(&caller(other, NEAR), "base::f").status,
        Status::Unresolved
    );
    let rebound = "use local::Debug;\n#[derive(Debug)]\nstruct S;\nfn caller() { base::f(); }\n";
    assert_eq!(
        status(&caller(rebound, NEAR), "base::f").status,
        Status::Unresolved
    );
}
