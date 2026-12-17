// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Test only (feature `dump`): print the parse outcome of files as JSON lines.
//!
//! `archkeel-python-collector --dump <minor> <root>` reads one source tree path a line on stdin.
//! The test that compared each outcome with the failure that the Python collector gave for the
//! same bytes is deleted with the Python core. `stack` is the bound of the parser stack of the
//! scan (AD-334 point 5), to measure a corpus against `MAX_STACK`. This module is not part of the
//! release binary.

use std::io::{BufRead, Write};

use archkeel_facts::pyminor::PyMinor;
use archkeel_source::SourceTree;
use serde_json::{json, Value};

use crate::parse::limits::stack_bound;
use crate::parse::parse;
use crate::source::{decode, Lines};

/// The outcome of one file: `null` for a tree, else the exception, the line and the message.
fn outcome(raw: Option<&[u8]>, minor: PyMinor) -> (Value, Option<usize>) {
    let Some(raw) = raw else {
        return (
            json!({"exception": "OSError", "line": 1, "message": "unreadable"}),
            None,
        );
    };
    let Some(text) = decode(raw) else {
        return (
            json!({"exception": "UnicodeDecodeError", "line": 1, "message": "UnicodeDecodeError"}),
            None,
        );
    };
    let stack = stack_bound(text, &Lines::new(text), minor);
    let found = match parse(text, minor) {
        Ok(_) => Value::Null,
        Err(failure) => json!({
            "exception": failure.exception.as_str(),
            "line": failure.line,
            "message": failure.message,
        }),
    };
    (found, Some(stack))
}

/// Print the parse outcome and stack for each source tree path on stdin.
pub fn run(minor: &str, root: &str) -> Result<(), String> {
    let minor = PyMinor::decode(minor)?;
    let mut source_tree = SourceTree::new(root);
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let rel = line.map_err(|error| format!("cannot read stdin: {error}"))?;
        let (found, stack) = outcome(source_tree.read(&rel).as_deref(), minor);
        let row = json!({"file": rel, "outcome": found, "stack": stack});
        writeln!(out, "{row}").map_err(|error| format!("cannot write: {error}"))?;
    }
    Ok(())
}
