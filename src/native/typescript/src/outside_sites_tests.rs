// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use std::time::Instant;

use archkeel_facts::data::OperationAnchor;

use super::{enclosing_item, runtime_site, runtime_sites};
use crate::source::{Source, Span};
use crate::syntax::Parsers;

#[test]
fn two_hundred_thousand_link_chain_with_require_in_middle_resolves_enclosing_item() {
    let mut text = String::from("export function outer() { return a");
    for _ in 0..100_000 {
        text.push_str(".b()");
    }
    let needle = "require('./other')";
    let call_start = text.len() + ".b(".len();
    text.push_str(".b(");
    text.push_str(needle);
    text.push(')');
    let call_end = call_start + needle.len();
    for _ in 0..99_999 {
        text.push_str(".b()");
    }
    text.push_str("; }\n");

    let mut parsers = Parsers::new();
    let (tree, _) = parsers
        .parse_file("src/deep_site.ts", true, text.as_bytes())
        .expect("parsed tree");
    let source = Source::new(text.as_bytes());
    let span = source.byte_span(call_start..call_end);

    let started = Instant::now();
    let single = runtime_site(tree.root_node(), &span, text.as_bytes(), "src/deep_site.ts");
    let batch = runtime_sites(
        tree.root_node(),
        &[&span],
        text.as_bytes(),
        "src/deep_site.ts",
    );
    let elapsed = started.elapsed();

    let expected_anchor = OperationAnchor::of("[[\"function_declaration\",\"outer\"]]", needle);
    assert!(expected_anchor.is_some());
    assert_eq!(single, batch.get(&(call_start, call_end)).cloned());
    assert!(single.is_some());
    assert_eq!(
        enclosing_item(tree.root_node(), &span, text.as_bytes()).as_deref(),
        Some("[[\"function_declaration\",\"outer\"]]")
    );
    assert!(
        elapsed.as_secs_f64() < 5.0,
        "200k-link runtime_site resolution took {elapsed:?}"
    );
}

#[test]
fn nested_enclosing_items_and_variable_declarator_naming() {
    let text = concat!(
        "namespace N {\n",
        "  export class C {\n",
        "    m() {\n",
        "      const arrow = () => {\n",
        "        const fn = function() { return require('./x'); };\n",
        "        return fn;\n",
        "      };\n",
        "      return arrow;\n",
        "    }\n",
        "  }\n",
        "}\n",
    );
    let mut parsers = Parsers::new();
    let (tree, _) = parsers
        .parse_file("src/nested.ts", true, text.as_bytes())
        .expect("parsed tree");
    let needle = "require('./x')";
    let start = text.find(needle).expect("needle present");
    let span = Source::new(text.as_bytes()).byte_span(start..start + needle.len());
    let got = enclosing_item(tree.root_node(), &span, text.as_bytes());
    assert_eq!(
        got.as_deref(),
        Some(
            "[[\"internal_module\",\"N\"],[\"class_declaration\",\"C\"],[\"method_definition\",\"m\"],[\"arrow_function\",\"arrow\"],[\"function_expression\",\"fn\"]]"
        )
    );
    let single = runtime_site(tree.root_node(), &span, text.as_bytes(), "src/nested.ts");
    let batch = runtime_sites(tree.root_node(), &[&span], text.as_bytes(), "src/nested.ts");
    assert!(single.is_some());
    assert_eq!(single, batch.get(&(start, start + needle.len())).cloned());
}

#[test]
fn batch_runtime_sites_matches_single_runtime_site_on_nested_and_edge_spans() {
    let text = concat!(
        "class A {\n",
        "  m() {\n",
        "    const f = () => require(require('./inner'));\n",
        "    return f;\n",
        "  }\n",
        "}\n",
    );
    let mut parsers = Parsers::new();
    let (tree, _) = parsers
        .parse_file("src/batch.ts", true, text.as_bytes())
        .expect("parsed tree");
    let root = tree.root_node();
    let bytes = text.as_bytes();
    let source = Source::new(bytes);

    let outer_req = "require(require('./inner'))";
    let inner_req = "require('./inner')";
    let outer_start = text.find(outer_req).expect("outer require");
    let inner_start = text.find(inner_req).expect("inner require");
    let straddle_start = text.find("() =>").expect("arrow") + 3;
    let straddle_end = inner_start + inner_req.len();

    let s_outer = source.byte_span(outer_start..outer_start + outer_req.len());
    let s_inner = source.byte_span(inner_start..inner_start + inner_req.len());
    let s_straddle = source.byte_span(straddle_start..straddle_end);
    let s_empty = Span {
        line: 1,
        end_line: 1,
        column: 1,
        excerpt: String::new(),
        bytes: outer_start..outer_start,
    };
    let s_space = source.byte_span(outer_start - 1..outer_start);
    let s_oob = Span {
        line: 1,
        end_line: 1,
        column: 1,
        excerpt: String::new(),
        bytes: 0..bytes.len() + 10,
    };

    let all = [&s_outer, &s_inner, &s_straddle, &s_empty, &s_space, &s_oob];
    let batch = runtime_sites(root, &all, bytes, "src/batch.ts");
    assert_eq!(batch.len(), 3);
    for span in all {
        assert_eq!(
            batch.get(&(span.bytes.start, span.bytes.end)).cloned(),
            runtime_site(root, span, bytes, "src/batch.ts"),
            "mismatch for span {:?}",
            span.bytes
        );
    }
}

#[test]
fn two_hundred_thousand_link_chain_batch_runtime_sites_handles_many_spans() {
    let mut text = String::from("export function outer() { return a");
    let mut ranges = Vec::new();
    for i in 0..200_000 {
        if i % 20_000 == 10_000 {
            let needle = "require('./dep')";
            let start = text.len() + ".b(".len();
            text.push_str(".b(");
            text.push_str(needle);
            text.push(')');
            ranges.push(start..start + needle.len());
        } else {
            text.push_str(".b()");
        }
    }
    text.push_str("; }\n");

    let mut parsers = Parsers::new();
    let (tree, _) = parsers
        .parse_file("src/deep_many.ts", true, text.as_bytes())
        .expect("parsed tree");
    let bytes = text.as_bytes();
    let source = Source::new(bytes);
    let spans: Vec<Span> = ranges.iter().map(|r| source.byte_span(r.clone())).collect();
    let refs: Vec<&Span> = spans.iter().collect();

    let started = Instant::now();
    let batch = runtime_sites(tree.root_node(), &refs, bytes, "src/deep_many.ts");
    let elapsed = started.elapsed();

    assert_eq!(batch.len(), 10);
    for span in &spans {
        assert_eq!(
            batch.get(&(span.bytes.start, span.bytes.end)).cloned(),
            runtime_site(tree.root_node(), span, bytes, "src/deep_many.ts")
        );
    }
    assert!(
        elapsed.as_secs_f64() < 5.0,
        "batch 200k-link runtime_sites took {elapsed:?}"
    );
}

#[test]
fn typeof_global_existence_guard_is_no_access_while_property_read_stays_unresolved() {
    for safe in [
        "export const hasWin = typeof window !== 'undefined';",
        "export const hasWinParen = typeof (window) === 'undefined';",
        "export const hasGlobal = typeof globalThis !== 'undefined';",
    ] {
        let mut parsers = Parsers::new();
        let parsed = crate::parse::parse(&mut parsers, "src/a.ts", safe.as_bytes());
        assert!(parsed.first_error.is_none(), "{safe}");
        assert!(
            parsed.global_accesses.is_empty(),
            "{safe}: {:?}",
            parsed.global_accesses
        );
    }
    for unsafe_read in [
        "export const h = typeof window.innerHeight;",
        "export const x = typeof window[k];",
        "export const s = typeof window !== 'undefined' ? window.localStorage : null;",
    ] {
        let mut parsers = Parsers::new();
        let parsed = crate::parse::parse(&mut parsers, "src/a.ts", unsafe_read.as_bytes());
        assert!(parsed.first_error.is_none(), "{unsafe_read}");
        assert!(!parsed.global_accesses.is_empty(), "{unsafe_read}");
    }
}
