// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_facts::data::CallData;
use archkeel_facts::vocab::Status;
use archkeel_facts::CallFact;

use crate::collect::tests::run;

#[test]
fn an_associated_call_through_an_alias_keeps_its_open_name() {
    let collected = run(
        &[
            ("crates/Cargo.toml", "[package]\nname = \"app\"\n"),
            (
                "crates/src/lib.rs",
                "pub mod cli; pub mod facade; pub mod http;",
            ),
            (
                "crates/src/cli.rs",
                "pub fn run() { crate::facade::ClientAlias::send(); }",
            ),
            (
                "crates/src/facade.rs",
                "pub type ClientAlias = crate::http::Client;",
            ),
            (
                "crates/src/http.rs",
                "pub struct Client; impl Client { pub fn send() {} }",
            ),
        ],
        false,
    );
    assert_eq!(collected.calls.len(), 1);
    let fact = collected.calls[0].payload();
    assert!(
        matches!(fact, CallFact::Calls(call)
            if call.expression == "crate::facade::ClientAlias::send"
                && call.open_name.as_deref() == Some("send")
                && call.status == Status::Unresolved),
        "{fact:?}"
    );
}

#[test]
fn open_names_cover_unresolved_methods_and_workspace_macros() {
    let result = run(
        &[
            ("crates/Cargo.toml", "[package]\nname = \"app\"\n"),
            (
                "crates/src/lib.rs",
                "
                #[macro_use]
                mod error;
                struct Item;
                impl Item {
                    fn done(&self) {}
                    fn run(&self) { self.done(); }
                }
                fn run(item: Item) {
                    item.done();
                    print_error!();
                    crate::print_error!();
                    println!(\"outside\");
                }
                ",
            ),
            (
                "crates/src/error.rs",
                "#[macro_export]\nmacro_rules! print_error { () => {} }\n",
            ),
        ],
        false,
    );
    let mut names: Vec<_> = result
        .calls
        .iter()
        .filter_map(|row| match row.payload() {
            CallFact::Calls(call) => Some((
                call.expression.as_str(),
                call.open_name.as_deref(),
                call.status == Status::Resolved,
            )),
            _ => None,
        })
        .collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            ("crate::print_error!", Some("print_error"), false),
            ("done", None, true),
            ("done", Some("done"), false),
            ("print_error!", Some("print_error"), false),
            ("println!", None, false),
        ]
    );
}

#[test]
fn lexical_and_conditional_calls_do_not_get_targets() {
    let result = run(
        &[
            ("crates/Cargo.toml", "[package]\nname = \"app\"\n"),
            (
                "crates/src/lib.rs",
                r"
                fn local() {}
                use crate::local as alias;
                #[cfg(unix)]
                fn conditional() {}
                #[cfg(not(unix))]
                fn conditional() {}

                fn exact() {
                    local();
                    alias();
                    crate::local();
                }

                fn shadowed(local: fn()) {
                    local();
                    self::local();
                }

                fn block_import() {
                    use crate::local as alias;
                    alias();
                }

                fn cfg_call() {
                    conditional();
                    #[cfg(unix)]
                    crate::local();
                }

                fn indirect(callback: fn() -> fn()) {
                    callback()();
                    let _ = || crate::local();
                    let _ = String::new().len();
                    stringify!(local());
                }
                ",
            ),
        ],
        false,
    );
    let calls: Vec<&CallData> = result
        .calls
        .iter()
        .filter_map(|row| match row.payload() {
            CallFact::Calls(call) => Some(call),
            _ => None,
        })
        .collect();
    let resolved: Vec<_> = calls
        .iter()
        .filter(|call| call.status == Status::Resolved)
        .collect();
    assert_eq!(resolved.len(), 4, "{calls:#?}");
    for call in resolved {
        assert_eq!(call.targets, ["ns.app.local"]);
        assert!(call.target_evidence_ids.is_some());
    }
    let unresolved: Vec<_> = calls
        .iter()
        .filter(|call| call.status == Status::Unresolved)
        .collect();
    // Keep the bare call inside `stringify!(local())` without a custom std-macro allowlist.
    assert_eq!(unresolved.len(), 11);
    assert!(unresolved
        .iter()
        .any(|call| call.expression == "crate::local"
            && call.reason.as_deref() == Some("The call is in a nested callable or item")
            && !matches!(
                call.source_definition_id,
                archkeel_facts::nullable::Nullable::Value(_)
            )));
    for call in unresolved {
        assert!(call.targets.is_empty());
        assert!(call.reason.is_some());
    }
    assert!(calls.iter().any(|call| call.expression == "stringify!"
        && call.reason.as_deref() == Some("Macro expansion can contain calls that are not read")));
}

#[test]
fn relative_module_calls_need_one_unshadowed_binding() {
    let result = run(
        &[
            (
                "crates/Cargo.toml",
                "[package]\nname = \"app\"\nedition = \"2021\"\n",
            ),
            (
                "crates/src/lib.rs",
                r"
                mod sibling;
                use crate::sibling as alias;

                fn block_shadow() {
                    use crate::other as sibling;
                    sibling::finish();
                }

                fn same_targets() {
                    sibling::finish();
                    crate::sibling::finish();
                    alias::finish();
                }

                mod other {
                    pub(crate) fn finish() {}
                }

                mod nested {
                    mod sibling {
                        pub(super) fn finish() {}
                    }

                    fn shadowed() {
                        use crate::other as sibling;
                        sibling::finish();
                    }
                }

                #[allow(non_camel_case_types)]
                fn generic<sibling: Dispatch>() {
                    sibling::finish();
                }

                trait Dispatch {
                    fn finish();
                }

                mod conflict {
                    mod second {
                        pub(super) fn finish() {}
                    }

                    macro_rules! second { () => {} }

                    fn call() {
                        second::finish();
                    }
                }

                #[cfg(unix)]
                mod conditional {
                    pub(super) fn finish() {}
                }

                #[cfg(not(unix))]
                mod conditional {
                    pub(super) fn finish() {}
                }

                #[cfg(unix)]
                use self::conditional as maybe;
                #[cfg(not(unix))]
                use self::other as maybe;

                fn platform() {
                    conditional::finish();
                    maybe::finish();
                }
                ",
            ),
            ("crates/src/sibling.rs", "pub(crate) fn finish() {}"),
        ],
        false,
    );
    let calls: Vec<_> = result
        .calls
        .iter()
        .filter_map(|row| match row.payload() {
            CallFact::Calls(call) => Some(call),
            _ => None,
        })
        .collect();
    assert_eq!(calls.len(), 9);
    let expected = calls
        .iter()
        .find(|call| call.expression == "crate::sibling::finish")
        .and_then(|call| call.target_evidence_ids.clone())
        .expect("the rooted call proves a target");
    for call in calls {
        if call.source_scope.ends_with(".same_targets") {
            assert_eq!(call.status, Status::Resolved, "{}", call.expression);
            assert_eq!(call.targets, ["ns.app.sibling.finish"]);
            assert_eq!(call.target_evidence_ids.as_ref(), Some(&expected));
        } else {
            assert_eq!(
                call.status,
                Status::Unresolved,
                "{} in {}",
                call.expression,
                call.source_scope
            );
            assert!(call.targets.is_empty());
        }
    }
}

#[test]
fn a_bare_call_through_a_glob_reexport_keeps_its_open_name() {
    let collected = run(
        &[
            ("crates/Cargo.toml", "[package]\nname = \"app\"\n"),
            (
                "crates/src/lib.rs",
                "pub mod caller; pub mod facade; pub mod net; pub mod other;",
            ),
            (
                "crates/src/caller.rs",
                "use crate::facade::*; pub fn run() { let _ = send(); let _ = vec![send()]; let _ = send::<u8>(); let _ = vec![send::<u8>()]; }",
            ),
            ("crates/src/facade.rs", "pub use crate::net::send;"),
            ("crates/src/net.rs", "pub fn send<T>() -> u8 { 1 }"),
            ("crates/src/other.rs", "pub fn unrelated() -> u8 { 0 }"),
        ],
        false,
    );
    let mut kept: Vec<_> = collected
        .calls
        .iter()
        .filter_map(|row| match row.payload() {
            CallFact::Calls(call)
                if call.open_name.as_deref() == Some("send")
                    && call.status == Status::Unresolved =>
            {
                Some((call.expression.as_str(), call.reason.as_deref()))
            }
            _ => None,
        })
        .collect();
    kept.sort_unstable();
    assert_eq!(
        kept,
        [
            ("<call>", Some("The callee is not a simple function path")),
            ("send", Some("A macro receives the tokens of the call")),
            ("send", Some("A macro receives the tokens of the call")),
            (
                "send",
                Some("The path does not name one unconditional function in this crate target"),
            ),
        ],
        "{:#?}",
        collected.calls
    );
    assert!(
        !collected.calls.iter().any(|row| matches!(
            row.payload(),
            CallFact::Calls(call) if call.open_name.as_deref() == Some("unrelated")
        )),
        "{:#?}",
        collected.calls
    );
}

#[test]
fn a_repetition_path_in_macro_tokens_emits_an_unread_macro_gap() {
    let collected = run(
        &[
            ("crates/Cargo.toml", "[package]\nname = \"app\"\n"),
            (
                "crates/src/lib.rs",
                "pub fn run() { define!(pub trait Bound: $($path)::+ {}); }",
            ),
        ],
        false,
    );
    assert!(
        collected
            .gaps
            .iter()
            .any(|gap| gap.title == "The scan cannot read all paths in macro define"),
        "{:#?}",
        collected.gaps
    );
}

#[test]
fn unread_empty_or_unknown_macro_facts_veto_read_coverage() {
    use crate::builder::Builder;
    use crate::tree::Module;
    use crate::type_reach_facts::Facts;
    use serde_json::json;

    let absorb = |records: &[&[&str]]| {
        let mut facts = Facts::default();
        let build = json!({ "test": false });
        let mut lines = vec![r#"{"k":"str","v":["src/lib.rs"]}"#.to_owned()];
        for found in records {
            lines.push(
                json!({ "k": "macro_call", "file": 0, "line": 1, "col": 15, "found": found })
                    .to_string(),
            );
        }
        lines.push(r#"{"k":"end","lines":1}"#.to_owned());
        let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        facts.absorb(&build, refs.into_iter()).unwrap();
        facts
    };

    let source = "pub fn run() { define!(pub trait Bound: $($path)::+ {}); }";
    let scan = crate::scan::scan(source, &Default::default(), false).unwrap();
    let module = Module {
        rel: "src/lib.rs".to_owned(),
        module: "ns.app".to_owned(),
        crate_index: 0,
        target: "ns.app".to_owned(),
        is_test: false,
        has_children: false,
        first_line: source.to_owned(),
        blank: false,
        scan,
        gated: false,
        gates: None,
        test_build: false,
    };

    let has_gap = |type_reach: Vec<Facts>| {
        let mut builder = Builder::default();
        builder.type_reach = type_reach;
        builder.unread_macros(std::slice::from_ref(&module));
        builder
            .take_gaps()
            .iter()
            .any(|gap| gap.title == "The scan cannot read all paths in macro define")
    };

    // Positive + unread vetoes in both orders within one Facts.
    assert!(has_gap(vec![absorb(&[&["site"], &["unread"]])]));
    assert!(has_gap(vec![absorb(&[&["unread"], &["site"]])]));
    // Positive + unread vetoes in both orders across two Facts.
    assert!(has_gap(vec![absorb(&[&["site"]]), absorb(&[&["unread"]])]));
    assert!(has_gap(vec![absorb(&[&["unread"]]), absorb(&[&["site"]])]));
    // Empty, not_built, and unknown sentinels veto coverage.
    assert!(has_gap(vec![absorb(&[&[]])]));
    assert!(has_gap(vec![absorb(&[&["not_built"]])]));
    assert!(has_gap(vec![absorb(&[&["mystery"]])]));
    assert!(has_gap(vec![absorb(&[&["site", "mystery"]])]));
    // Genuinely complete positive coverage across all records suppresses the gap.
    assert!(!has_gap(vec![
        absorb(&[&["site", "language", "standard_library"]]),
        absorb(&[&["outside_crate", "same_module"]]),
    ]));
}
