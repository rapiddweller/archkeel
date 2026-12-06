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
        .unwrap_or_else(|| panic!("{expression}: {found:#?}"))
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
