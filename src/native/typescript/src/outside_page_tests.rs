// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::{PageScript, script_sources};

fn loaded(page: &[u8]) -> Vec<PageScript> {
    script_sources(page)
        .loaded
        .into_iter()
        .map(|(_, script)| script)
        .collect()
}

#[test]
fn script_urls_keep_case() {
    let page = br#"<script SRC="../Boot.js"></script><script type="module" src="App.js"></script>"#;
    assert_eq!(
        loaded(page),
        vec![
            PageScript::Source {
                module: false,
                url: "../Boot.js".to_owned()
            },
            PageScript::Source {
                module: true,
                url: "App.js".to_owned()
            }
        ]
    );
}

#[test]
fn incomplete_script_is_unresolved() {
    assert!(!script_sources(b"<script src='x.js'").gaps.is_empty());
    assert!(!script_sources(b"<script src='x.js'>").gaps.is_empty());
}

#[test]
fn a_script_in_a_comment_is_a_gap() {
    assert!(
        !script_sources(b"<!-- <script src='x.js'></script> -->")
            .gaps
            .is_empty()
    );
}

#[test]
fn a_script_in_a_template_is_a_gap() {
    assert!(
        !script_sources(b"<template><script src='x.js'></script></template>")
            .gaps
            .is_empty()
    );
}

#[test]
fn a_script_in_noscript_is_a_gap() {
    assert!(
        !script_sources(b"<noscript><script src='x.js'></script></noscript>")
            .gaps
            .is_empty()
    );
}

#[test]
fn a_script_in_foreign_content_is_a_gap() {
    assert!(
        !script_sources(b"<svg><script src='x.js'></script></svg>")
            .gaps
            .is_empty()
    );
    assert!(
        !script_sources(b"<math><script src='x.js'></script></math>")
            .gaps
            .is_empty()
    );
}

#[test]
fn a_non_javascript_type_is_a_gap() {
    assert!(
        !script_sources(b"<script type='application/json' src='x.js'></script>")
            .gaps
            .is_empty()
    );
}

#[test]
fn inert_context_gaps_do_not_block_inline_observation() {
    let page = b"<title>Title</title><style>body{color:red}</style>\
        <svg><defs><marker><path d='M0 0'></path></marker></defs></svg>\
        <script type='application/json'>{}</script><script>1;</script>";
    let scripts = script_sources(page);
    assert_eq!(scripts.gaps.len(), 4);
    assert!(!scripts.admission_incomplete);
    assert_eq!(scripts.loaded.len(), 1);
}

#[test]
fn ambiguous_context_blocks_inline_observation() {
    for page in [
        b"<title>x</title ><script>1;</script></title>".as_slice(),
        b"<svg><script>1;</script></svg><script>1;</script>".as_slice(),
        b"<script type='application/json' type='text/javascript'>{}</script><script>1;</script>"
            .as_slice(),
    ] {
        assert!(script_sources(page).admission_incomplete);
    }
}

#[test]
fn an_inline_script_is_loaded() {
    let scripts = script_sources(b"<script>globalThis.x = 1;</script>");
    assert!(matches!(
        scripts.loaded.as_slice(),
        [(_, PageScript::Inline { module: false, .. })]
    ));
    assert!(scripts.gaps.is_empty());
}

#[test]
fn a_script_in_an_attribute_is_not_loaded() {
    let page = br#"<div data-code="<script src='unrelated.js'></script>"></div>"#;
    assert!(script_sources(page).loaded.is_empty());
}

#[test]
fn a_proven_load_and_an_uncertain_context_are_both_recorded() {
    let page =
        b"<script src='boot.js'></script><template><script src='other.js'></script></template>";
    let scripts = script_sources(page);
    assert_eq!(
        loaded(page),
        vec![PageScript::Source {
            module: false,
            url: "boot.js".to_owned()
        }]
    );
    assert_eq!(scripts.gaps.len(), 1);
}

#[test]
fn an_uncertain_context_does_not_hide_a_later_load() {
    let page = br#"<template><template><script>"</template>";</script>
        <script src='other.js'></script></template></template><script src='boot.js'></script>"#;
    let scripts = script_sources(page);
    assert_eq!(
        loaded(page),
        vec![PageScript::Source {
            module: false,
            url: "boot.js".to_owned()
        }]
    );
    assert_eq!(scripts.gaps.len(), 1);
}

#[test]
fn a_comment_gap_does_not_hide_a_later_script() {
    let page = b"<!-- <script src='ignored.js'></script> --><script src='boot.js'></script>";
    let scripts = script_sources(page);
    assert_eq!(
        loaded(page),
        vec![PageScript::Source {
            module: false,
            url: "boot.js".to_owned()
        }]
    );
    assert_eq!(scripts.gaps.len(), 1);
}
