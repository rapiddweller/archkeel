// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use std::time::Instant;

use super::{trusted, Form};
use crate::parse::parse;
use crate::scan::scan;
use crate::source::Source;
use crate::syntax::Parsers;

fn chain_with_middle(half: usize, mid: &str) -> String {
    let mut text = String::from("export const v = a");
    for _ in 0..half {
        text.push_str(".b()");
    }
    text.push_str(mid);
    for _ in 0..half.saturating_sub(1) {
        text.push_str(".b()");
    }
    text.push_str(";\n");
    text
}

fn measure_parse(rel: &str, text: &str) -> (crate::parse::Parsed, std::time::Duration) {
    let mut parsers = Parsers::new();
    let started = Instant::now();
    let parsed = parse(&mut parsers, rel, text.as_bytes());
    (parsed, started.elapsed())
}

#[test]
fn two_hundred_thousand_link_call_chain_with_import_in_middle() {
    let small = chain_with_middle(10_000, ".b(import('./other'))");
    let (_, small_elapsed) = measure_parse("src/deep_20k.ts", &small);
    let large = chain_with_middle(100_000, ".b(import('./other'))");
    let (parsed, elapsed) = measure_parse("src/deep.ts", &large);

    assert!(parsed.first_error.is_none());
    assert_eq!(parsed.references.len(), 1);
    let reference = &parsed.references[0];
    assert_eq!(reference.form, Form::DynamicImport);
    assert_eq!(reference.specifier.as_deref(), Some("./other"));
    assert!(!reference.type_only);
    assert!(!reference.module_level);
    assert_eq!(reference.span.excerpt, "import('./other')");
    let ratio = elapsed.as_secs_f64() / small_elapsed.as_secs_f64().max(0.05);
    assert!(
        elapsed.as_secs_f64() < 10.0 && ratio < 25.0,
        "200k-link chain with middle import took {elapsed:?} (20k={small_elapsed:?}, ratio={ratio:.1}x)"
    );
}

#[test]
fn two_hundred_thousand_link_call_chain_with_require_in_middle() {
    let small = chain_with_middle(10_000, ".b(require('./other'))");
    let (_, small_elapsed) = measure_parse("src/deep_req_20k.ts", &small);
    let large = chain_with_middle(100_000, ".b(require('./other'))");
    let (parsed, elapsed) = measure_parse("src/deep_req.ts", &large);

    assert!(parsed.first_error.is_none());
    assert_eq!(parsed.references.len(), 1);
    let reference = &parsed.references[0];
    assert_eq!(reference.form, Form::Require);
    assert_eq!(reference.specifier.as_deref(), Some("./other"));
    assert_eq!(reference.span.excerpt, "require('./other')");
    assert!(parsed
        .runtime_site(&reference.span, "src/deep_req.ts")
        .is_some());
    let ratio = elapsed.as_secs_f64() / small_elapsed.as_secs_f64().max(0.05);
    assert!(
        elapsed.as_secs_f64() < 10.0 && ratio < 25.0,
        "200k-link chain with middle require took {elapsed:?} (20k={small_elapsed:?}, ratio={ratio:.1}x)"
    );
}

#[test]
fn two_hundred_thousand_link_type_query_chain_tracks_query_start_and_in_type() {
    let prefix = "export type T = ";
    let mut text = String::from(prefix);
    text.push_str("typeof import('./other')");
    for _ in 0..200_000 {
        text.push_str(".b()");
    }
    text.push_str(";\n");

    let mut parsers = Parsers::new();
    let (tree, grammar) = parsers
        .parse_file("src/deep_type.ts", true, text.as_bytes())
        .expect("parsed tree");
    let source = Source::new(text.as_bytes());
    let found = scan(&grammar.kinds, &source, tree.root_node());
    let started = Instant::now();
    let extracted = trusted(&source, tree.root_node(), &found);
    let elapsed = started.elapsed();

    assert_eq!(extracted.trusted.len(), 1);
    let reference = &extracted.trusted[0];
    assert_eq!(reference.form, Form::ImportType);
    assert_eq!(reference.specifier.as_deref(), Some("./other"));
    assert!(reference.type_only);
    assert_eq!(reference.span.bytes.start, prefix.len());
    assert!(reference
        .span
        .excerpt
        .starts_with("typeof import('./other')"));
    assert!(
        elapsed.as_secs_f64() < 5.0,
        "200k-link type query took {elapsed:?}"
    );
}

#[test]
fn two_hundred_thousand_link_chain_inside_syntax_error_is_dropped() {
    let mut text = String::from("function broken( { const v = a");
    for _ in 0..100_000 {
        text.push_str(".b()");
    }
    text.push_str(".b(import('./other'))");
    for _ in 0..99_999 {
        text.push_str(".b()");
    }
    text.push_str(";\n");

    let mut parsers = Parsers::new();
    let (tree, grammar) = parsers
        .parse_file("src/deep_err.ts", true, text.as_bytes())
        .expect("parsed tree");
    assert!(tree.root_node().has_error());
    let source = Source::new(text.as_bytes());
    let found = scan(&grammar.kinds, &source, tree.root_node());
    let started = Instant::now();
    let extracted = trusted(&source, tree.root_node(), &found);
    let elapsed = started.elapsed();

    assert!(extracted.trusted.is_empty());
    assert!(
        elapsed.as_secs_f64() < 5.0,
        "200k-link error walk took {elapsed:?}"
    );
}

#[test]
fn type_assertion_and_query_start_and_error_edge_cases() {
    let text = concat!(
        "import top from './top';\n",
        "namespace N { import inner = require('./inner'); }\n",
        "const a = x as import('./as_rhs').T;\n",
        "const b = import('./as_lhs') as Promise<unknown>;\n",
        "const c = x satisfies import('./sat_rhs').T;\n",
        "const d = import('./sat_lhs') satisfies unknown;\n",
        "type Q1 = typeof import('./q1').a().b;\n",
        "type Q2 = typeof (import('./q2')).a;\n",
        "function bad( {\n",
        "const e = import('./repaired');\n",
    );
    let parsed = parse(&mut Parsers::new(), "src/edges.ts", text.as_bytes());
    assert!(parsed.first_error.is_some());
    let summary: Vec<_> = parsed
        .references
        .iter()
        .map(|r| {
            (
                r.form,
                r.specifier.as_deref(),
                r.type_only,
                r.module_level,
                r.span.excerpt.as_str(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        vec![
            (
                Form::Import,
                Some("./top"),
                false,
                true,
                "import top from './top';"
            ),
            (
                Form::ImportEquals,
                Some("./inner"),
                false,
                false,
                "import inner = require('./inner');"
            ),
            (
                Form::ImportType,
                Some("./as_rhs"),
                true,
                false,
                "import('./as_rhs')"
            ),
            (
                Form::DynamicImport,
                Some("./as_lhs"),
                false,
                false,
                "import('./as_lhs')"
            ),
            (
                Form::ImportType,
                Some("./sat_rhs"),
                true,
                false,
                "import('./sat_rhs')"
            ),
            (
                Form::DynamicImport,
                Some("./sat_lhs"),
                false,
                false,
                "import('./sat_lhs')"
            ),
            (
                Form::ImportType,
                Some("./q1"),
                true,
                false,
                "typeof import('./q1').a().b"
            ),
            (
                Form::ImportType,
                Some("./q2"),
                true,
                false,
                "import('./q2')"
            ),
        ]
    );
}
