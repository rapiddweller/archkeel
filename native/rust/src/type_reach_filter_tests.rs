// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// AD-1550: `resolved_elsewhere` separates the named doubt from the execution doubt of a call.

use crate::type_reach::bind_artifact_source;
use crate::type_reach_facts::Facts;
use crate::type_reach_filter::Filter;
use serde_json::json;
use std::collections::BTreeSet;

const TABLE: &str = r#"["crates/app/src/a.rs","crates/app/src/b.rs","crates/app/src/c.rs"]"#;
const B: &str = "crates/app/src/b.rs";
const AT: (&str, i64, i64) = ("crates/app/src/a.rs", 3, 9);

fn filter_of(calls: &[&str]) -> Filter<'static> {
    let mut facts = Facts::empty();
    let mut lines = vec![
        r#"{"k":"build","test":false}"#.to_owned(),
        format!("{{\"k\":\"str\",\"v\":{TABLE}}}"),
    ];
    lines.extend(calls.iter().map(|call| (*call).to_owned()));
    facts.absorb(&lines.join("\n")).unwrap();
    Filter::new(
        Box::leak(Box::new(vec![facts])),
        &BTreeSet::new(),
        false,
        |_, _, _| Err(Vec::new()),
    )
}

#[test]
fn a_call_to_another_file_settles_the_named_doubt() {
    let call = r#"{"k":"call","file":0,"line":3,"col":9,"callee_file":2,"touch":[],"open":null}"#;
    let filter = filter_of(&[call]);
    assert_eq!(
        Filter::resolved_elsewhere(Some(&filter), B, AT, None),
        Some(false)
    );
}

#[test]
fn an_argument_that_can_run_the_target_keeps_the_execution_doubt() {
    let touch = r#"{"k":"call","file":0,"line":3,"col":9,"callee_file":2,"touch":[1],"open":null}"#;
    let open = r#"{"k":"call","file":0,"line":3,"col":9,"callee_file":2,"touch":[],"open":"fn"}"#;
    for call in [touch, open] {
        let filter = filter_of(&[call]);
        assert_eq!(
            Filter::resolved_elsewhere(Some(&filter), B, AT, None),
            Some(true)
        );
    }
}

#[test]
fn a_call_to_the_target_or_an_unknown_place_settles_nothing() {
    let call = r#"{"k":"call","file":0,"line":3,"col":9,"callee_file":1,"touch":[],"open":null}"#;
    let filter = filter_of(&[call]);
    assert_eq!(Filter::resolved_elsewhere(Some(&filter), B, AT, None), None);
    assert_eq!(
        Filter::resolved_elsewhere(Some(&filter), B, ("crates/app/src/a.rs", 4, 9), None),
        None
    );
    assert_eq!(Filter::resolved_elsewhere(None, B, AT, None), None);
}

#[test]
fn two_callees_at_one_place_settle_nothing() {
    let one = r#"{"k":"call","file":0,"line":3,"col":9,"callee_file":2,"touch":[],"open":null}"#;
    let two = r#"{"k":"call","file":0,"line":3,"col":9,"callee_file":0,"touch":[],"open":null}"#;
    let filter = filter_of(&[one, two]);
    assert_eq!(Filter::resolved_elsewhere(Some(&filter), B, AT, None), None);
}

#[test]
fn a_macro_link_needs_the_same_exact_callee_even_in_one_file() {
    let one = r#"{"k":"call","file":0,"line":3,"col":9,"callee":2,"callee_file":2,"touch":[],"open":null,"macro_site":[3,1]}"#;
    let two = r#"{"k":"call","file":0,"line":3,"col":9,"callee":1,"callee_file":2,"touch":[],"open":null,"macro_site":[3,1]}"#;
    let invoke = Some((3, 1));
    let valid = filter_of(&[one]);
    assert_eq!(
        Filter::resolved_elsewhere(Some(&valid), B, AT, invoke),
        Some(false)
    );
    assert_eq!(
        Filter::resolved_elsewhere(Some(&valid), B, AT, Some((3, 2))),
        None
    );
    let ambiguous = filter_of(&[one, two]);
    assert_eq!(
        Filter::resolved_elsewhere(Some(&ambiguous), B, AT, invoke),
        None
    );
}

fn artifact(root: &str, modules: &[(&str, &str)], files: &[&str], test: bool) -> String {
    let build = json!({
        "k": "build", "test": test, "artifact_sources": [root, modules],
        "files": files.iter().map(|path| [*path, "hash"]).collect::<Vec<_>>(),
    });
    format!("{build}\n{{\"k\":\"str\",\"v\":[]}}\n")
}

#[test]
fn a_test_or_another_target_does_not_prove_the_product_source_is_absent() {
    let root = "src/main.rs";
    let file = "src/conditional.rs";
    let source = "native.app.conditional";
    let mut active = Facts::empty();
    active
        .absorb(&artifact(
            root,
            &[("conditional", file)],
            &[root, file],
            false,
        ))
        .unwrap();
    let mut unread = Facts::empty();
    unread.absorb(&artifact(root, &[], &[root], true)).unwrap();
    unread
        .absorb(&artifact("src/lib.rs", &[], &["src/lib.rs"], false))
        .unwrap();
    let mut other_owner = Facts::empty();
    other_owner
        .absorb(&artifact(root, &[], &[root], false))
        .unwrap();
    other_owner
        .absorb(&artifact(
            "src/lib.rs",
            &[("alias", file)],
            &["src/lib.rs", file],
            false,
        ))
        .unwrap();
    let mut read = Facts::empty();
    read.absorb(&artifact(root, &[], &[root], false)).unwrap();
    let mut generated = Facts::empty();
    generated
        .absorb(&artifact(
            root,
            &[("conditional", "/out/generated.rs")],
            &[root, "/out/generated.rs"],
            false,
        ))
        .unwrap();
    let mut matrix = [active, unread, other_owner, read, generated];
    bind_artifact_source(&mut matrix, source, root, "conditional", file);
    assert_eq!(
        matrix.map(|facts| facts.inactive_sources.contains(source)),
        [false, false, false, true, false]
    );
}
