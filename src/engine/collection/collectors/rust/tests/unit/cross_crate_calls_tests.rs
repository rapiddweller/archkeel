// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: `calls.rs`. A call into another crate is never bound by a name (AD-3425).

use archkeel_facts::data::CallData;
use archkeel_facts::vocab::Status;
use archkeel_facts::CallFact;

use crate::collect::tests::run;

const BASE: &str = "[package]\nname = \"base\"\n";
const FUNCTION: &str = "pub fn f() {}\n";
const NEAR: &str = "base = { path = \"../base\" }";
const REASON: &str = "cross_crate_target_not_proven";

fn calls(files: &[(&str, &str)]) -> Vec<CallData> {
    run(files, false)
        .calls
        .iter()
        .filter_map(|row| match row.payload() {
            CallFact::Calls(call) => Some(call.clone()),
            _ => None,
        })
        .collect()
}

fn app(dependency: &str) -> String {
    format!("[package]\nname = \"app\"\n[dependencies]\n{dependency}\n")
}

/// The calls of `app` with `source` as its library, beside the library `base`.
fn caller(source: &str, dependency: &str) -> Vec<CallData> {
    calls(&[
        ("crates/base/Cargo.toml", BASE),
        ("crates/base/src/lib.rs", FUNCTION),
        ("crates/app/Cargo.toml", &app(dependency)),
        ("crates/app/src/lib.rs", source),
        (
            "crates/app/src/local.rs",
            "pub mod base { pub fn f() {} }\n",
        ),
        ("crates/app/src/macros.rs", SHADOW),
    ])
}

const SHADOW: &str = "macro_rules! println { () => { mod base { pub fn f() {} } }; }\n";

fn call<'a>(found: &'a [CallData], expression: &str) -> &'a CallData {
    found
        .iter()
        .find(|call| call.expression == expression)
        .expect("the call is in the reply")
}

fn assert_not_proven(found: &[CallData], expression: &str) {
    let call = call(found, expression);
    assert_eq!(call.status, Status::Unresolved, "{call:#?}");
    assert!(call.targets.is_empty() && call.target_evidence_ids.is_none());
    let reason = call.reason.as_deref().unwrap_or_default();
    assert!(reason.starts_with(REASON), "{reason}");
}

/// The call through a dependency: no name proves the target, whatever the manifest says.
#[test]
fn a_call_through_a_dependency_is_unresolved_with_a_named_reason() {
    let found = caller("fn caller() { base::f(); }\n", NEAR);
    assert_not_proven(&found, "base::f");
    let aliased = caller("use base::f;\nfn caller() { f(); }\n", NEAR);
    assert_not_proven(&aliased, "f");
    let registry = caller("fn caller() { base::f(); }\n", "base = \"1\"");
    assert_not_proven(&registry, "base::f");
}

/// The counter-examples of the reviews: each one gives a wrong edge to a name resolver, and
/// stays unresolved by construction, with no exception list.
#[test]
fn the_shapes_that_broke_the_name_fallback_stay_unresolved() {
    let shapes = [
        // Codex 1: a glob import binds `base` to a local module.
        "mod local;\nuse local::*;\nfn caller() { base::f(); }\n",
        // Codex 3: a macro in item position generates `mod base`.
        "macro_rules! local { () => { mod base { pub fn f() {} } }; }\nlocal!();\nfn caller() { base::f(); }\n",
        // F1: a macro with the name of a silent `std` macro shadows it.
        "macro_rules! println { () => { mod base { pub fn f() {} } }; }\nprintln!();\nfn caller() { base::f(); }\n",
        // B1: the same macro comes from another file through `#[macro_use]`.
        "#[macro_use]\nmod macros;\nprintln!();\nfn caller() { base::f(); }\n",
        // N1: `#[macro_use] extern crate` of a crate that the scan does not hold.
        "#[macro_use]\nextern crate unscanned;\nfn caller() { base::f(); }\n",
        // N2: a macro in a file that `include!` adds.
        "include!(\"local.rs\");\nfn caller() { base::f(); }\n",
        // An attribute or a derive that the scan cannot read.
        "#[derive(Unknown)]\nstruct S;\nfn caller() { base::f(); }\n",
    ];
    for source in shapes {
        assert_not_proven(&caller(source, NEAR), "base::f");
    }
    // Codex 2: the dependency path leaves the scan roots, an unrelated scanned `base` exists.
    let outside = caller(
        "fn caller() { base::f(); }\n",
        "base = { path = \"../../external/base\" }",
    );
    assert_not_proven(&outside, "base::f");
}

/// A re-export of a dependency function, a type alias of a dependency type and a glob import of a
/// dependency leave no path that starts with the dependency: unresolved, with the plain reason
/// (AD-3425).
#[test]
fn a_re_export_a_type_alias_and_a_glob_of_a_dependency_stay_unresolved() {
    let reexport = caller("pub use base::f;\nfn caller() { crate::f(); }\n", NEAR);
    let alias = caller("type T = base::Thing;\nfn caller() { T::new(); }\n", NEAR);
    let glob = caller("use base::*;\nfn caller() { f(); }\n", NEAR);
    for (found, expression) in [(&reexport, "crate::f"), (&alias, "T::new"), (&glob, "f")] {
        let call = call(found, expression);
        assert_eq!(call.status, Status::Unresolved, "{call:#?}");
        assert!(call.targets.is_empty() && call.target_evidence_ids.is_none());
        let reason = call.reason.as_deref().unwrap_or_default();
        assert!(!reason.starts_with(REASON), "{expression}: {reason}");
    }
}

/// Resolution inside one crate target is as it was: a name proves a function there.
#[test]
fn a_call_inside_one_crate_target_still_resolves() {
    let found = caller(
        "fn helper() {}\nfn caller() { helper(); crate::helper(); }\n",
        NEAR,
    );
    for expression in ["helper", "crate::helper"] {
        let call = call(&found, expression);
        assert_eq!(call.status, Status::Resolved, "{call:#?}");
        assert_eq!(call.targets, ["ns.app.helper"]);
    }
}

/// A call into the standard library is not a call into a crate of the workspace: its reason is
/// the plain one.
#[test]
fn a_call_into_the_standard_library_keeps_the_plain_reason() {
    let found = caller("fn caller() { std::mem::drop(1); }\n", NEAR);
    let call = call(&found, "std::mem::drop");
    assert_eq!(call.status, Status::Unresolved);
    assert!(!call
        .reason
        .as_deref()
        .unwrap_or_default()
        .starts_with(REASON));
}

/// The calls of a real tree and how many resolve across crates. Since AD-3425 was amended the count
/// across crates is zero by construction; the test stays as the measurement of the resolved calls.
/// `ARCHKEEL_MEASURE_ROOT=<git work tree> cargo test -p archkeel-rust-collector --lib
/// measure_calls_of_a_real_tree -- --ignored --nocapture`.
#[test]
#[ignore = "measurement only: set ARCHKEEL_MEASURE_ROOT"]
fn measure_calls_of_a_real_tree() {
    use archkeel_facts::envelope::{Dirty, Profile, Provenance};
    use archkeel_facts::protocol::Version;
    use archkeel_facts::request::{RustRequest, RustSettings, Scope, SourceInput};
    let root = std::env::var("ARCHKEEL_MEASURE_ROOT").expect("the root of the tree to measure");
    let request = RustRequest {
        protocol_version: Version::V17,
        source: SourceInput {
            root: root.clone(),
            git_head: "a".repeat(40),
            dirty: Dirty::Known(false),
        },
        scope: Scope {
            roots: vec!["native".to_owned()],
            namespace: "ns".to_owned(),
            exclude_test_sources: Some(true),
        },
        resolver: RustSettings::default(),
    };
    let provenance = Provenance::native(Profile::Rust, ("1", "d"), ("1.88.0", "1.88"));
    let result = crate::collect::collect(&request, provenance, None, None, &[]);
    let (mut total, mut resolved, mut across, mut named) = (0, 0, 0, 0);
    let krate = |name: &str| name.split('.').take(2).collect::<Vec<_>>().join(".");
    for row in &result.calls {
        let CallFact::Calls(data) = row.payload() else {
            continue;
        };
        total += 1;
        named += usize::from(
            data.reason
                .as_deref()
                .is_some_and(|r| r.starts_with(REASON)),
        );
        if data.status == Status::Resolved {
            resolved += 1;
            if data.targets.first().map(|target| krate(target)) != Some(krate(&data.source_scope)) {
                across += 1;
            }
        }
    }
    println!(
        "MEASURE root={root} calls={total} resolved={resolved} cross_crate_resolved={across} not_proven={named}"
    );
}
