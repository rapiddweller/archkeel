// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Migrated parse-refusal tests (previously run through the test-only `--dump` binary).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

use archkeel_facts::pyminor::PyMinor;
use serde_json::Value;

use super::parse;
use crate::source::decode;

const MINORS: [PyMinor; 4] = [
    PyMinor::Py311,
    PyMinor::Py312,
    PyMinor::Py313,
    PyMinor::Py314,
];

fn minor_key(minor: PyMinor) -> &'static str {
    match minor {
        PyMinor::Py311 => "3.11",
        PyMinor::Py312 => "3.12",
        PyMinor::Py313 => "3.13",
        PyMinor::Py314 => "3.14",
    }
}

fn pin_key(minor: PyMinor) -> &'static str {
    match minor {
        PyMinor::Py311 => "11",
        PyMinor::Py312 => "12",
        PyMinor::Py313 => "13",
        PyMinor::Py314 => "14",
    }
}

fn parse_bytes(raw: &[u8], minor: PyMinor) -> Result<(), String> {
    let text = decode(raw).ok_or_else(|| "UnicodeDecodeError".to_owned())?;
    parse(text, minor).map(|_| ()).map_err(|f| f.message)
}

fn decode_hex(hex: &str) -> Vec<u8> {
    let bytes = hex.as_bytes();
    (0..bytes.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("valid hex byte"))
        .collect()
}

fn tests_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../../tests")
}

#[test]
fn source_audit_cases_match_cpython_across_supported_minors() {
    let unpack_before_star = format!("({}*rest) = values", "x,".repeat(256));
    let pattern_before_star = format!("match value:\n case [{}*rest]: pass", "_,".repeat(256));
    // (name, source, refused_on_3_11, refused_on_3_12, refused_on_3_13, refused_on_3_14)
    let cases: Vec<(&str, &str, [bool; 4])> = vec![
        ("unpack-before-star", &unpack_before_star, [true; 4]),
        ("pattern-before-star", &pattern_before_star, [true; 4]),
        (
            "nonlocal-before-global",
            "def f():\n x=0\n def g():\n  nonlocal x\n  global x",
            [true; 4],
        ),
        (
            "mangled-parameters",
            "class C:\n def f(__x, _C__x): pass",
            [true; 4],
        ),
        (
            "comp-inner-rebind",
            "[x for x in values if (y := 1) for y in values]",
            [true; 4],
        ),
        ("async-await-list", "[await x for x in values]", [true; 4]),
        (
            "generic-default-walrus",
            "def f[T](x=(y := 1)): pass",
            [true, false, false, false],
        ),
        (
            "generic-default-yield",
            "def f():\n def g[T](x=(yield)): pass",
            [true, false, false, false],
        ),
        (
            "docstring-surrogate",
            "'\\ud800'",
            [false, false, true, true],
        ),
        ("assigned-surrogate", "x = '\\ud800'", [false; 4]),
        ("non-doc-surrogate", "pass\n'\\ud800'", [false; 4]),
        ("fstring-surrogate", "f'\\ud800'", [false; 4]),
        (
            "named-surrogate",
            "'\\N{CJK UNIFIED IDEOGRAPH-04E00}'",
            // stringcheck::named_escape rejects non-canonical 5-digit hex on 3.13/3.14 (stricter than CPython 3.13).
            [false, false, true, true],
        ),
        (
            "unicode15-name",
            "'\\N{KAWI LETTER A}'",
            [true, false, false, false],
        ),
        (
            "lambda-yield-alias",
            "type X = lambda: (yield)",
            [true, false, false, false],
        ),
        (
            "lambda-walrus-alias",
            "type X = lambda: (x := 1)",
            [true, false, false, false],
        ),
        (
            "unpacked-vararg-annotation",
            "def f(*args: *Ts): pass",
            [false; 4],
        ),
        (
            "starred-regular-annotation",
            "def f(arg: *Ts): pass",
            [true; 4],
        ),
    ];
    for (name, source, expected_refused) in cases {
        for (minor, refused) in MINORS.into_iter().zip(expected_refused) {
            let found = parse(source, minor).map(|_| ()).map_err(|f| f.message);
            assert_eq!(
                found.is_err(),
                refused,
                "{name} on {}: {found:?}",
                minor_key(minor)
            );
        }
    }
}

#[test]
fn review_corpus_keeps_one_hundred_sources_and_matches_cpython_refusals() {
    let raw = include_str!("../../../../../../../tests/python_compile_refusals.json");
    let data: Value = serde_json::from_str(raw).expect("valid refusals JSON");
    let cases = data["sources"].as_array().expect("sources array");
    let ids: BTreeSet<&str> = cases
        .iter()
        .map(|row| row["id"].as_str().expect("id string"))
        .collect();
    assert_eq!(ids.len(), 100);
    assert_eq!(cases.len(), 100);

    for row in cases {
        let id = row["id"].as_str().expect("id string");
        let cpython = row["cpython"].as_object().expect("cpython object");
        let minors: BTreeSet<&str> = cpython.keys().map(String::as_str).collect();
        assert_eq!(minors, BTreeSet::from(["3.11", "3.12", "3.13", "3.14"]));

        let source_bytes = row["source"]
            .as_str()
            .map(|text| text.as_bytes().to_vec())
            .or_else(|| {
                row["source"]
                    .as_object()
                    .and_then(|obj| obj["hex"].as_str())
                    .map(decode_hex)
            })
            .expect("source must be a string or hex object");
        for minor in MINORS {
            let key = minor_key(minor);
            let accepted = cpython[key]["accepted"].as_bool().expect("accepted bool");
            let found = parse_bytes(&source_bytes, minor);
            if accepted {
                assert!(
                    found.is_ok(),
                    "{id} on {key} unexpectedly refused: {found:?}"
                );
            } else {
                let message = found.expect_err(&format!("{id} on {key} was accepted"));
                assert!(!message.is_empty(), "{id} on {key} had empty message");
            }
        }
    }
}

#[test]
fn review_scope_sources_match_cpython_across_supported_minors() {
    let mut cases: Vec<(String, String, [bool; 4])> =
        vec![
        ("generator-await-module", "(await x for x in y)", [true; 4]),
        (
            "generator-await-function",
            "def f():\n    return (await x for x in y)",
            [true; 4],
        ),
        (
            "handler-nonlocal",
            "def f():\n    try: pass\n    except E as x: pass\n    def g():\n        nonlocal x",
            [true; 4],
        ),
        (
            "lambda-global",
            "def f():\n    lambda: x\n    global x",
            [true; 4],
        ),
        (
            "comprehension-global",
            "[x for x in y]\nglobal x",
            [true; 4],
        ),
        (
            "walrus-comprehension-global",
            "[x := y for y in values]\nglobal x",
            [true; 4],
        ),
        (
            "lambda-default-comprehension-global",
            "[lambda a=(x := y): a for y in values]\nglobal x",
            [true; 4],
        ),
        (
            "lambda-default-global",
            "def f():\n    lambda a=x: a\n    global x",
            [false; 4],
        ),
        (
            "lambda-local-walrus-global",
            "def f():\n    lambda: (x := 1)\n    global x",
            [true; 4],
        ),
        // expressioncheck refuses attribute __debug__ writes/deletes on 3.14 (see parse_tests.rs).
        ("debug-augment", "a.__debug__ += 1", [true, true, true, false]),
        ("debug-delete", "del a.__debug__", [true, true, true, false]),
        (
            "debug-delete-tuple",
            "del (a.__debug__, b.__debug__)",
            [true, true, true, false],
        ),
        (
            "relative-future",
            "from .__future__ import annotations\nfrom __future__ import division",
            [true, true, false, false],
        ),
    ]
        .into_iter()
        .map(|(n, s, ok)| (n.to_owned(), s.to_owned(), ok))
        .collect();

    for (name, pattern) in [
        ("capture", "x"),
        ("star", "[*x]"),
        ("mapping", "{**x}"),
        ("as", "1 as x"),
    ] {
        cases.push((
            format!("pattern-{name}-nonlocal"),
            format!(
                "def f():\n    match value:\n        case {pattern}: pass\n    def g():\n        nonlocal x"
            ),
            [true; 4],
        ));
    }

    for (name, source, expected_accepted) in cases {
        for (minor, accepted) in MINORS.into_iter().zip(expected_accepted) {
            let found = parse(&source, minor).map(|_| ()).map_err(|f| f.message);
            assert_eq!(
                found.is_ok(),
                accepted,
                "{name} on {}: {found:?}",
                minor_key(minor)
            );
        }
    }
}

#[test]
fn gap_names_the_check_that_refuses_the_source() {
    for (source, reason) in [
        ("await x", "await outside an async function"),
        ("return", "return outside a function"),
        ("continue", "loop control outside a loop"),
    ] {
        let found = parse(source, PyMinor::Py312).map(|_| ()).expect_err(source);
        assert_eq!(found.message, reason, "{source}");
    }
}

#[test]
fn two_remaining_parser_false_refusal_classes_are_named() {
    let mut cases: Vec<(String, &'static str)> = [0x17000u32, 0x17FFF, 0x187F7]
        .into_iter()
        .map(|point| {
            (
                format!("x = '\\N{{TANGUT IDEOGRAPH-{point:X}}}'"),
                "Got unexpected unicode",
            )
        })
        .collect();
    cases.push((
        "x = f'{a:\n}'".to_owned(),
        "f-string: newlines are not allowed in format specifiers when using single quotes",
    ));
    for (source, reason) in cases {
        let found = parse(&source, PyMinor::Py312)
            .map(|_| ())
            .expect_err(&source);
        assert_eq!(found.message, reason, "{source}");
    }
}

#[test]
fn review_families_h1_to_h5_hold_in_each_source_position() {
    let tests = tests_dir();
    let script = "import json, sys; sys.path.insert(0, sys.argv[1]); \
                  from python_compile_review_families import families; \
                  print(json.dumps(families()))";
    let output = Command::new("python3")
        .args(["-c", script])
        .arg(&tests)
        .output()
        .expect("python3 must run to generate H1-H5 review families");
    assert!(
        output.status.success(),
        "family generator failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let families: BTreeMap<String, BTreeMap<String, String>> =
        serde_json::from_slice(&output.stdout).expect("valid families JSON");
    let pins_raw = std::fs::read_to_string(tests.join("python_compile_review_families.json"))
        .expect("read family pins");
    let pins: BTreeMap<String, BTreeMap<String, Value>> =
        serde_json::from_str(&pins_raw).expect("valid family pins JSON");

    let all_names: BTreeSet<&str> = families
        .values()
        .flat_map(|cases| cases.keys().map(String::as_str))
        .collect();
    let pin_names: BTreeSet<&str> = pins.keys().map(String::as_str).collect();
    assert_eq!(pin_names, all_names);

    for (family, cases) in &families {
        for (name, source) in cases {
            let row = &pins[name];
            for minor in MINORS {
                let compiler_refuses = !row[pin_key(minor)].is_null();
                let found = parse(source, minor).map(|_| ()).map_err(|f| f.message);
                assert_eq!(
                    found.is_err(),
                    compiler_refuses,
                    "{family}/{name} on {}: {found:?}",
                    minor_key(minor)
                );
            }
        }
    }
}
