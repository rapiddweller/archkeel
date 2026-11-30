// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// AD-1550: `resolved_elsewhere` separates the named doubt from the execution doubt of a call.

use crate::type_reach_facts::Facts;
use crate::type_reach_filter::Filter;
use std::collections::BTreeSet;

const TABLE: &str = r#"["crates/app/src/a.rs","crates/app/src/b.rs","crates/app/src/c.rs","alloc::String::as_str","other::as_str"]"#;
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
fn cfg_inactivity_needs_the_written_site_and_every_read_unit() {
    let text = "fn run(value: String) {\n    #[cfg(feature = \"hot\")]\n    let _hold = value.as_str();\n}\n";
    let scan = crate::scan::scan(text, &BTreeSet::from(["hot".to_owned()]), true).unwrap();
    let site = &scan.method_calls.first().unwrap().site;
    let at = (AT.0, site.line, site.column);
    let cold_read = format!(
        r#"{{"k":"build","test":false,"files":[["{}","hash"]],"cfg_args":[]}}"#,
        at.0
    );
    let hot_read = format!(
        r#"{{"k":"build","test":false,"files":[["{}","hash"]],"cfg_args":["feature=\"hot\""]}}"#,
        at.0
    );
    let no_read = r#"{"k":"build","test":false,"files":[],"cfg_args":[]}"#;
    let strings = format!("{{\"k\":\"str\",\"v\":{TABLE}}}");
    let call = format!(
        r#"{{"k":"call","file":0,"line":{},"col":{},"callee":3,"callee_file":null,"touch":[],"open":null}}"#,
        at.1, at.2,
    );
    let conflicting_test = call.replace(r#""callee_file":null"#, r#""test":true,"callee_file":1"#);
    let open = call.replace(r#""open":null"#, r#""open":"<unresolved>""#);
    let workspace = call.replace(r#""callee_file":null"#, r#""callee_file":2"#);
    let another_foreign = call.replace(r#""callee":3"#, r#""callee":4"#);
    for (reads, active, expected) in [
        (vec![&cold_read[..]], &call, Some(false)),
        (vec![no_read], &call, None),
        (vec![&cold_read, &hot_read], &call, None),
        (vec![&cold_read], &open, None),
        (vec![&cold_read], &workspace, None),
    ] {
        let mut builds = vec![Facts::empty(), Facts::empty()];
        for read in reads {
            builds[0].absorb(&format!("{read}\n{strings}")).unwrap();
        }
        builds[1]
            .absorb(&format!("{hot_read}\n{strings}\n{active}"))
            .unwrap();
        crate::type_reach::bind_inactive_calls(&mut builds, at.0, |features| {
            scan.inactive_calls(features)
        });
        let filter = Filter::new(&builds, &BTreeSet::new(), true, |_, _, _| Err(Vec::new()));
        assert_eq!(Filter::resolved_elsewhere(Some(&filter), B, at), expected);
        let mut another_build = Facts::empty();
        another_build
            .absorb(&format!("{hot_read}\n{strings}\n{another_foreign}"))
            .unwrap();
        builds.push(another_build);
        let filter = Filter::new(&builds, &BTreeSet::new(), true, |_, _, _| Err(Vec::new()));
        assert_eq!(Filter::resolved_elsewhere(Some(&filter), B, at), None);
        builds.pop();
        builds[1].absorb(&format!("{hot_read}\n{strings}")).unwrap();
        let filter = Filter::new(&builds, &BTreeSet::new(), true, |_, _, _| Err(Vec::new()));
        assert_eq!(Filter::resolved_elsewhere(Some(&filter), B, at), None);
        builds[0]
            .absorb(&format!("{cold_read}\n{strings}\n{conflicting_test}"))
            .unwrap();
        let filter = Filter::new(&builds, &BTreeSet::new(), true, |_, _, _| Err(Vec::new()));
        assert_eq!(Filter::resolved_elsewhere(Some(&filter), B, at), None);
    }
}

#[test]
fn a_call_to_another_file_settles_the_named_doubt() {
    let call = r#"{"k":"call","file":0,"line":3,"col":9,"callee_file":2,"touch":[],"open":null}"#;
    let filter = filter_of(&[call]);
    assert_eq!(
        Filter::resolved_elsewhere(Some(&filter), B, AT),
        Some(false)
    );
}

#[test]
fn an_argument_that_can_run_the_target_keeps_the_execution_doubt() {
    let touch = r#"{"k":"call","file":0,"line":3,"col":9,"callee_file":2,"touch":[1],"open":null}"#;
    let open = r#"{"k":"call","file":0,"line":3,"col":9,"callee_file":2,"touch":[],"open":"fn"}"#;
    for call in [touch, open] {
        let filter = filter_of(&[call]);
        assert_eq!(Filter::resolved_elsewhere(Some(&filter), B, AT), Some(true));
    }
}

#[test]
fn a_call_to_the_target_or_an_unknown_place_settles_nothing() {
    let call = r#"{"k":"call","file":0,"line":3,"col":9,"callee_file":1,"touch":[],"open":null}"#;
    let filter = filter_of(&[call]);
    assert_eq!(Filter::resolved_elsewhere(Some(&filter), B, AT), None);
    assert_eq!(
        Filter::resolved_elsewhere(Some(&filter), B, ("crates/app/src/a.rs", 4, 9)),
        None
    );
    assert_eq!(Filter::resolved_elsewhere(None, B, AT), None);
}

#[test]
fn two_callees_at_one_place_settle_nothing() {
    let one = r#"{"k":"call","file":0,"line":3,"col":9,"callee_file":2,"touch":[],"open":null}"#;
    let two = r#"{"k":"call","file":0,"line":3,"col":9,"callee_file":0,"touch":[],"open":null}"#;
    let filter = filter_of(&[one, two]);
    assert_eq!(Filter::resolved_elsewhere(Some(&filter), B, AT), None);
}
