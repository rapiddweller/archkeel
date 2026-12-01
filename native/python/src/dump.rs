// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Test only (feature `dump`): print the parse outcome of files as JSON lines.
//!
//! `archkeel-python-collector --dump <minor> <root>` reads one snapshot path a line on stdin.
//! The test that compared each outcome with the failure that the Python collector gave for the
//! same bytes is deleted with the Python core. `stack` is the bound of the parser stack of the
//! scan (AD-334 point 5), to measure a corpus against `MAX_STACK`. This module is not part of the
//! release binary.

use std::io::{BufRead, Write};

use archkeel_facts::pyminor::PyMinor;
use archkeel_snapshot::Snapshot;
use serde_json::{json, Value};

use crate::parse::limits::stack_bound;
use crate::parse::parse;
use crate::source::{decode, Lines};

/// The outcome of one file: `null` for a tree, else the exception, the line and the message.
fn outcome(raw: Option<Vec<u8>>, minor: PyMinor) -> Value {
    let Some(raw) = raw else {
        return json!({"exception": "OSError", "line": 1, "message": "unreadable"});
    };
    let Some(text) = decode(&raw) else {
        return json!({"exception": "UnicodeDecodeError", "line": 1, "message": "UnicodeDecodeError"});
    };
    match parse(text, minor) {
        Ok(_) => Value::Null,
        Err(failure) => json!({
            "exception": failure.exception.as_str(),
            "line": failure.line,
            "message": failure.message,
        }),
    }
}

/// Write one JSON line for each snapshot path on stdin; `row` gives the line, or `None` for none.
fn each_file(
    minor: &str,
    root: &str,
    mut row: impl FnMut(Option<Vec<u8>>, &str, PyMinor) -> Option<Value>,
) -> Result<(), String> {
    let minor = PyMinor::decode(minor)?;
    let mut snapshot = Snapshot::new(root);
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let rel = line.map_err(|error| format!("cannot read stdin: {error}"))?;
        if let Some(found) = row(snapshot.read(&rel), &rel, minor) {
            writeln!(out, "{found}").map_err(|error| format!("cannot write: {error}"))?;
        }
    }
    Ok(())
}

/// Print the parse outcome and stack for each snapshot path on stdin.
pub fn run(minor: &str, root: &str) -> Result<(), String> {
    each_file(minor, root, |raw, rel, minor| {
        let text = raw.as_deref().and_then(decode);
        let stack = text.map(|text| stack_bound(text, &Lines::new(text), minor));
        let found = outcome(raw, minor);
        Some(json!({"file": rel, "outcome": found, "stack": stack}))
    })
}
