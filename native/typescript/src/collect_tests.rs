// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: Explore with a 9.0.0 request (AD-313). A scope that holds only test sources must not
// read as a complete scan of zero files.

use archkeel_facts::envelope::{Dirty, Profile};
use archkeel_facts::request::{Scope, Snapshot as SnapshotRequest, TypeScriptSettings};
use archkeel_wire::protocol::Version;

use super::*;
use archkeel_snapshot::test_tree::Tree;

pub(crate) fn request(tree: &Tree, exclude_test_sources: bool) -> TypeScriptRequest {
    TypeScriptRequest {
        protocol_version: Version::V9,
        snapshot: SnapshotRequest {
            root: tree.path(),
            git_head: "a".repeat(40),
            dirty: Dirty::Known(false),
        },
        scope: Scope {
            roots: vec!["src".to_owned()],
            namespace: "shop".to_owned(),
            exclude_test_sources: Some(exclude_test_sources),
        },
        resolver: TypeScriptSettings {
            tsconfig: "tsconfig.json".to_owned(),
            bundler: false,
        },
    }
}

pub(crate) fn provenance() -> Provenance {
    Provenance::native(
        Profile::TypeScript,
        ("0+unknown", &"0".repeat(64)),
        ("1.88.0", "1.88"),
    )
}

fn titles(facts: &Facts) -> Vec<&str> {
    facts.gaps.iter().map(|gap| gap.title.as_str()).collect()
}

#[test]
fn a_scope_of_only_test_sources_is_not_complete() {
    let tree = Tree::new(&[
        ("tsconfig.json", "{}"),
        ("src/a.test.ts", ""),
        ("src/tests/b.ts", ""),
    ]);
    let facts = collect(&request(&tree, true), provenance());
    assert!(facts.selected_files.is_empty());
    assert_eq!(titles(&facts), [NO_PRODUCTION_SOURCE]);
    let kept = collect(&request(&tree, false), provenance());
    assert_eq!(kept.selected_files, ["src/a.test.ts", "src/tests/b.ts"]);
    assert!(!titles(&kept).contains(&NO_PRODUCTION_SOURCE));
}

#[test]
fn a_production_file_beside_the_tests_removes_the_gap() {
    let tree = Tree::new(&[
        ("tsconfig.json", "{}"),
        ("src/a.ts", ""),
        ("src/a.test.ts", ""),
    ]);
    let facts = collect(&request(&tree, true), provenance());
    assert_eq!(facts.selected_files, ["src/a.ts"]);
    assert!(titles(&facts).is_empty());
}

#[test]
fn linked_reply_names_excluded_tests_and_keeps_production_names() {
    let tree = Tree::new(&[
        ("tsconfig.json", "{}"),
        ("src/latest.ts", ""),
        ("src/a.test.ts", ""),
        ("src/tests/helper.ts", ""),
    ]);
    let reply = crate::typed_reply(&request(&tree, true), provenance(), Version::V9).unwrap();
    assert_eq!(
        reply
            .facts
            .excluded_sources
            .iter()
            .map(|file| {
                (
                    file.path.as_str(),
                    file.module.as_ref().map(|name| name.as_str()),
                )
            })
            .collect::<Vec<_>>(),
        [
            ("src/a.test.ts", Some("shop.src.a_x2e_test_x2e_ts")),
            ("src/tests/helper.ts", Some("shop.src.tests.helper_x2e_ts")),
        ]
    );
    assert_eq!(reply.facts.coverage.selected_files, ["src/latest.ts"]);
}

// Consumer: a source file over the size limit. Its gap is UNKNOWN for that file only. The other
// files are still collected.
#[test]
fn a_source_over_the_size_limit_is_a_gap_and_the_others_are_collected() {
    let huge = "x".repeat(archkeel_snapshot::MAX_FILE_BYTES as usize + 1);
    let tree = Tree::new(&[
        ("tsconfig.json", "{}"),
        ("src/a.ts", ""),
        ("src/huge.ts", &huge),
    ]);
    let facts = collect(&request(&tree, false), provenance());

    // The file stays selected, as an unreadable file does; it has no file fact, only the gap.
    assert_eq!(facts.selected_files, ["src/a.ts", "src/huge.ts"]);
    assert_eq!(facts.files.len(), 1);
    assert_eq!(facts.files_read, 1);
    assert_eq!(
        titles(&facts),
        ["Source file over the size limit of 4194304 bytes: src/huge.ts"]
    );
}

#[test]
fn scanned_global_writes_are_windows_but_reads_are_not() {
    let tree = Tree::new(&[
        ("tsconfig.json", "{}"),
        ("src/a.ts", "export {}; window.value = globalThis.other;\n"),
    ]);
    let facts = collect(&request(&tree, true), provenance());
    assert!(facts.gaps.iter().any(|gap| {
        gap.title == "Global write in a scanned module" && gap.data.data().runtime_hazard
    }));
    let reads: Vec<_> = facts
        .gaps
        .iter()
        .filter(|gap| gap.title == "global access not decided")
        .collect();
    assert_eq!(reads.len(), 1);
    assert!(!reads[0].data.data().runtime_hazard);
}

#[test]
fn a_module_without_global_references_has_no_global_gap() {
    let tree = Tree::new(&[
        ("tsconfig.json", "{}"),
        ("src/a.ts", "export const value = 1;\n"),
    ]);
    let facts = collect(&request(&tree, true), provenance());
    assert!(!facts.gaps.iter().any(|gap| {
        gap.title == "Global write in a scanned module" || gap.title == "global access not decided"
    }));
}

#[test]
fn a_nested_lexical_binding_does_not_hide_an_outside_global_write() {
    let mut parsers = crate::syntax::Parsers::new();
    for source in [
        "export {}; function unrelated() { let window; } window.changed = 1;",
        "export {}; { let window; } window.changed = 1;",
        "export {}; { let { window } = source; } window.changed = 1;",
        "export {}; { let { key: [window] } = source; } window.changed = 1;",
        "export {}; function outer() { { const window = {}; } window.changed = 1; }",
        "export {}; window.changed = 1;",
    ] {
        let parsed = crate::parse::parse(&mut parsers, "src/a.ts", source.as_bytes());
        assert!(parsed.first_error.is_none(), "{source}");
        assert_eq!(parsed.global_writes.len(), 1, "{source}");
        parsers = crate::syntax::Parsers::new();
    }
}

#[test]
fn an_enclosing_or_uncertain_binding_does_not_claim_a_global_write() {
    let mut parsers = crate::syntax::Parsers::new();
    for source in [
        "export {}; { let window; window.changed = 1; }",
        "export {}; { let { window } = source; window.changed = 1; }",
        "export {}; function f() { let window; function g() { window.changed = 1; } }",
        "export {}; function f(window) { window.changed = 1; }",
    ] {
        let parsed = crate::parse::parse(&mut parsers, "src/a.ts", source.as_bytes());
        assert!(parsed.first_error.is_none(), "{source}");
        assert!(parsed.global_writes.is_empty(), "{source}");
        assert!(!parsed.global_accesses.is_empty(), "{source}");
        parsers = crate::syntax::Parsers::new();
    }
}

#[test]
fn with_scope_keeps_the_write_unresolved() {
    let source = b"function f(obj) { with (obj) { window.changed = 1; } } { let window; }";
    let mut parsers = crate::syntax::Parsers::new();
    let parsed = crate::parse::parse(&mut parsers, "src/a.js", source);
    assert!(parsed.first_error.is_none());
    assert_eq!(parsed.global_writes.len(), 1);
    assert!(parsed.global_writes[0].excerpt.starts_with("function f("));
    let assignment = parsed
        .global_accesses
        .iter()
        .find(|span| span.excerpt == "window.changed = 1")
        .expect("the assignment stays unresolved");
    assert!(parsed.runtime_site(assignment, "test").is_none());
}

#[test]
fn direct_eval_keeps_the_enclosing_scope_unresolved() {
    for source in [
        "function f() { eval('var window = {}'); { let window; } window.changed = 1; }",
        "function f() { (eval)('var window = {}'); { let window; } window.changed = 1; }",
    ] {
        let mut parsers = crate::syntax::Parsers::new();
        let parsed = crate::parse::parse(&mut parsers, "src/a.js", source.as_bytes());
        assert!(parsed.first_error.is_none());
        assert_eq!(parsed.global_writes.len(), 1);
        assert!(parsed.global_writes[0].excerpt.starts_with("function f("));
        let assignment = parsed
            .global_accesses
            .iter()
            .find(|span| span.excerpt == "window.changed = 1")
            .expect("the assignment stays unresolved");
        assert!(parsed.runtime_site(assignment, "test").is_none());
    }
}

#[test]
fn unrelated_function_and_var_bindings_do_not_hide_a_global_write() {
    for source in [
        "(function () { function unrelated(x) {} x = 1; })();",
        "(function () { function unrelated() { var x; } x = 1; })();",
    ] {
        let mut parsers = crate::syntax::Parsers::new();
        let parsed = crate::parse::parse(&mut parsers, "src/a.js", source.as_bytes());
        assert!(parsed.first_error.is_none(), "{source}");
        assert_eq!(parsed.global_writes.len(), 1, "{source}");
    }
}

#[test]
fn unsupported_binding_scope_keeps_the_write_unresolved() {
    for source in [
        "import { value as x } from './dep.js'; x.changed = 1;",
        "(function () { function unrelated() {} unrelated = 1; })();",
        "(function () { function unrelated() { function Object() {} } Object.assign(x, {changed: 1}); })();",
    ] {
        let mut parsers = crate::syntax::Parsers::new();
        let parsed = crate::parse::parse(&mut parsers, "src/a.js", source.as_bytes());
        assert!(parsed.first_error.is_none());
        assert!(parsed.global_writes.is_empty());
        assert!(!parsed.global_accesses.is_empty());
    }
}

#[test]
fn destructuring_assignment_is_unresolved() {
    let mut parsers = crate::syntax::Parsers::new();
    let parsed = crate::parse::parse(
        &mut parsers,
        "src/a.js",
        b"(function () { ({x} = source); })();",
    );
    assert!(parsed.first_error.is_none());
    assert!(parsed.global_writes.is_empty());
    assert!(!parsed.global_accesses.is_empty());
}

#[test]
fn loop_targets_use_the_same_global_write_reader() {
    for source in [
        "(function () { for (x of [1]) {} })();",
        "(function () { for (x in {a: 1}) {} })();",
        "(function () { for (window.x of [1]) {} })();",
        "(async function () { for await (x of [1]) {} })();",
    ] {
        let mut parsers = crate::syntax::Parsers::new();
        let parsed = crate::parse::parse(&mut parsers, "src/a.js", source.as_bytes());
        assert!(parsed.first_error.is_none(), "{source}");
        assert_eq!(parsed.global_writes.len(), 1, "{source}");
    }
}

#[test]
fn local_and_declared_loop_targets_are_not_global_writes() {
    for source in [
        "(function () { let x; for (x of [1]) {} })();",
        "(function () { for (let x of [1]) {} })();",
        "(function () { for (const x in {a: 1}) {} })();",
    ] {
        let mut parsers = crate::syntax::Parsers::new();
        let parsed = crate::parse::parse(&mut parsers, "src/a.js", source.as_bytes());
        assert!(parsed.first_error.is_none(), "{source}");
        assert!(parsed.global_writes.is_empty(), "{source}");
    }
}

#[test]
fn destructured_loop_target_is_unresolved() {
    for source in [
        "(function () { for ({x} of items) {} })();",
        "(function () { for (target().x of items) {} })();",
    ] {
        let mut parsers = crate::syntax::Parsers::new();
        let parsed = crate::parse::parse(&mut parsers, "src/a.js", source.as_bytes());
        assert!(parsed.first_error.is_none());
        assert!(parsed.global_writes.is_empty());
        assert!(!parsed.global_accesses.is_empty());
    }
}

#[test]
fn script_var_iteration_is_global_but_module_and_function_vars_are_not() {
    let mut parsers = crate::syntax::Parsers::new();
    let script = crate::parse::parse(&mut parsers, "script.js", b"for (var x of [1]) {}");
    assert!(script.first_error.is_none());
    assert_eq!(script.global_writes.len(), 1);
    assert_eq!(script.global_writes[0].excerpt, "x");

    for source in [
        "export {}; for (var x of [1]) {}",
        "(function () { for (var x of [1]) {} })();",
    ] {
        let mut parsers = crate::syntax::Parsers::new();
        let parsed = crate::parse::parse(&mut parsers, "script.js", source.as_bytes());
        assert!(parsed.first_error.is_none(), "{source}");
        assert!(parsed.global_writes.is_empty(), "{source}");
    }

    let mut parsers = crate::syntax::Parsers::new();
    let nested = crate::parse::parse(&mut parsers, "script.js", b"{ for (var x of [1]) {} }");
    assert!(nested.first_error.is_none());
    assert!(nested.global_writes.is_empty());
    assert!(!nested.global_accesses.is_empty());
}

#[test]
fn loop_member_of_a_local_parameter_has_unknown_object_identity() {
    let source = b"function f(target){for(target.x of [1]){}} f(globalThis)";
    let mut parsers = crate::syntax::Parsers::new();
    let parsed = crate::parse::parse(&mut parsers, "script.js", source);
    assert!(parsed.first_error.is_none());
    assert!(!parsed
        .global_writes
        .iter()
        .any(|span| span.excerpt == "target.x"));
    assert!(parsed
        .global_accesses
        .iter()
        .any(|span| span.excerpt == "target.x"));
}
