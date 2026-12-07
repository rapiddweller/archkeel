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
