// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Compare `is_space` and `is_word` of this collector with Python 3.11 (Unicode 14) and with the
// generated tables of the Dart collector (L-27). Run with `--nocapture` to read the report.
// The test skips when `python3.11` with Unicode 14.0.0 is not available.

use std::collections::BTreeSet;
use std::process::Command;

use super::{is_space, is_word};

const ORACLE: &str = r#"
import re, sys, unicodedata
print(sys.version_info[:2], unicodedata.unidata_version)
def ranges(pred):
    out, start = [], None
    for c in range(0x110000):
        ok = not 0xD800 <= c <= 0xDFFF and pred(chr(c))
        if ok and start is None:
            start = c
        if not ok and start is not None:
            out.append(f"{start:X}-{c - 1:X}")
            start = None
    if start is not None:
        out.append(f"{start:X}-10FFFF")
    return " ".join(out)
print(ranges(lambda s: s.isspace()))
print(ranges(lambda s: re.match(r"\w", s) is not None))
"#;

fn expand(text: &str) -> BTreeSet<u32> {
    let mut set = BTreeSet::new();
    for cell in text.split_whitespace() {
        let (start, end) = cell.split_once('-').expect("range");
        let start = u32::from_str_radix(start, 16).expect("hex");
        let end = u32::from_str_radix(end, 16).expect("hex");
        set.extend(start..=end);
    }
    set
}

/// The text of a `pub(crate) const NAME: &str = "\ ... ";` of the generated Dart table file.
fn dart_table(name: &str) -> String {
    let source = include_str!("../../dart/src/unicode_tables.rs");
    let head = format!("pub(crate) const {name}: &str = \"\\\n");
    let body = source.split(&head).nth(1).expect("table");
    let body = body.split("\";").next().expect("end");
    body.replace("\\\n", " ")
}

fn disagreement(label: &str, oracle: &BTreeSet<u32>, other: impl Fn(char) -> bool) -> usize {
    let mut extra = Vec::new();
    let mut missing = Vec::new();
    for code in (0..0x11_0000).filter(|c| !(0xD800..=0xDFFF).contains(c)) {
        let Some(c) = char::from_u32(code) else {
            continue;
        };
        match (other(c), oracle.contains(&code)) {
            (true, false) => extra.push(code),
            (false, true) => missing.push(code),
            _ => {}
        }
    }
    let show = |list: &[u32]| {
        list.iter()
            .take(8)
            .map(|c| format!("U+{c:04X}"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    eprintln!(
        "{label}: {} disagree. Not in Python: {} (e.g. {}). Only in Python: {} (e.g. {}).",
        extra.len() + missing.len(),
        extra.len(),
        show(&extra),
        missing.len(),
        show(&missing)
    );
    extra.len() + missing.len()
}

#[test]
fn the_text_rules_are_compared_with_python_311_and_the_dart_tables() {
    let Ok(run) = Command::new("python3.11")
        .args(["-I", "-c", ORACLE])
        .output()
    else {
        eprintln!("skipped: python3.11 is not available");
        return;
    };
    let text = String::from_utf8(run.stdout).expect("utf-8");
    let mut lines = text.lines();
    if lines.next() != Some("(3, 11) 14.0.0") {
        eprintln!("skipped: the oracle is not Python 3.11 with Unicode 14.0.0");
        return;
    }
    let space = expand(lines.next().expect("space"));
    let word = expand(lines.next().expect("word"));

    let dart_space = expand(&dart_table("SPACE"));
    let dart_word = expand(&dart_table("WORD"));

    let ts_space = disagreement("typescript is_space", &space, is_space);
    let ts_word = disagreement("typescript is_word", &word, is_word);
    let dt_space = disagreement("dart SPACE table", &space, |c| {
        dart_space.contains(&u32::from(c))
    });
    let dt_word = disagreement("dart WORD table", &word, |c| {
        dart_word.contains(&u32::from(c))
    });

    assert_eq!(
        dt_space + dt_word,
        0,
        "the Dart tables equal the oracle (L-27)"
    );
    assert_eq!(ts_space, 0, "TypeScript is_space equals str.isspace");
    // The TypeScript `is_word` is known to differ (`char::is_alphanumeric`); the count is the report.
    eprintln!("typescript is_word total disagreement: {ts_word}");
}
