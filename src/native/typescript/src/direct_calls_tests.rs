// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_facts::envelope::SectionName;
use archkeel_facts::nullable::Nullable;
use archkeel_facts::protocol::Version;
use archkeel_facts::{CommonData, Section};
use archkeel_snapshot::test_tree::Tree;

use crate::collect::tests::{provenance, request};

#[test]
fn witnesses_preserve_the_local_and_named_import_edges() {
    let source = "
import { test } from 'node:test';
import { changed as run } from './provider';
function helper() { return run(); }
test('calls the helper', () => helper());
";
    let tree = Tree::new(&[
        ("tsconfig.json", "{}"),
        ("src/provider.ts", "export function changed() { return 1; }"),
        ("src/consumer.test.ts", source),
    ]);
    let mut ask = request(&tree, false);
    let verification = crate::typed_reply(&ask, provenance(), Version::V9).unwrap();
    assert!(verification.facts.direct_calls.is_none());
    assert!(!verification
        .facts
        .capabilities
        .sections
        .contains(&SectionName::Calls));

    ask.resolver.test_sources = Some(vec!["src/consumer.test.ts".to_owned()]);
    let observed = crate::typed_reply(&ask, provenance(), Version::V9).unwrap();
    let calls = observed
        .facts
        .sections
        .iter()
        .find_map(|section| match section {
            Section::Calls(rows) => Some(rows),
            _ => None,
        })
        .unwrap();
    let links = observed.facts.direct_calls.as_ref().unwrap();
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert_eq!(links.len(), 2, "{links:?}");
    for (name, imported) in [("helper", false), ("run", true)] {
        let call = calls
            .iter()
            .find(|call| call.data.data().expression == name)
            .unwrap();
        let link = links.iter().find(|link| link.0 == call.id).unwrap();
        assert_eq!(link.2.is_some(), imported);
    }
}

#[test]
fn an_ambiguous_callback_or_binding_cannot_prove_the_module_function() {
    for source in [
        "function helper() {}\n test('shadow', (helper) => helper());",
        "function helper() {}\n test('shadow', () => { const helper = other; helper(); });",
        "function helper() {}\nfunction write() { helper = other; }\ntest('rewrite', () => helper());",
        "function helper() {}\n test('dynamic', () => { eval('helper = other'); helper(); });",
        "function helper() {}\n test('reused', () => {}); fake('reused', () => helper());",
    ] {
        let source = format!("import {{ test }} from 'node:test';\n{source}");
        let tree = Tree::new(&[("tsconfig.json", "{}"), ("src/shadow.test.ts", &source)]);
        let mut ask = request(&tree, false);
        ask.resolver.test_sources = Some(vec!["src/shadow.test.ts".to_owned()]);
        let observed = crate::typed_reply(&ask, provenance(), Version::V9).unwrap();
        assert!(observed.facts.direct_calls.unwrap().is_empty(), "{source}");
    }
}

#[test]
fn written_jest_callbacks_link_nested_calls_to_immutable_exports_without_installation() {
    let source = "
import { expect, test } from '@jest/globals';
import { isDirty } from './provider';
test('dirty case', () => {
    const sample = { status: 'dirty' };
    expect(isDirty(sample)).toBe(true);
});
test('unrelated case', () => { expect(2).toBe(2); });
";
    let tree = Tree::new(&[
        (
            "package.json",
            r#"{"devDependencies":{"@jest/globals":"^29.4.3"}}"#,
        ),
        ("tsconfig.json", "{}"),
        (
            "src/provider.ts",
            "export type Sample = { status: string };
             export const isDirty = (value: Sample) => value.status === 'dirty';",
        ),
        ("src/consumer.test.ts", source),
    ]);
    let mut ask = request(&tree, false);
    let verification = crate::typed_reply(&ask, provenance(), Version::V9).unwrap();
    assert!(verification.facts.direct_calls.is_none());
    ask.resolver.test_sources = Some(vec!["src/consumer.test.ts".to_owned()]);
    let observed = crate::typed_reply(&ask, provenance(), Version::V9).unwrap();
    let (symbols, calls) = symbols_and_calls(&observed);
    let dirty = named_test(symbols, "dirty case").unwrap();
    let unrelated = named_test(symbols, "unrelated case").unwrap();
    let links = observed.facts.direct_calls.as_ref().unwrap();
    assert_eq!(links.len(), 1);
    let call = calls.iter().find(|call| call.id == links[0].0).unwrap();
    assert_eq!(call.data.data().expression, "isDirty");
    assert_eq!(
        call.data.data().source_definition_id,
        Nullable::Value(dirty.clone())
    );
    assert_ne!(
        call.data.data().source_definition_id,
        Nullable::Value(unrelated.clone())
    );
    assert!(links[0].2.is_some());
    assert!(observed.facts.imports.iter().any(|target| matches!(
        target, archkeel_facts::envelope::Target::Unresolved { specifier, .. }
            if specifier == "@jest/globals"
    )));
}

#[test]
fn missing_runner_metadata_and_shadowed_imports_withhold_edges() {
    for (manifest, body) in [
        ("{}", "expect(isDirty('x')).toBe(true);"),
        (
            r#"{"devDependencies":{"@jest/globals":"npm:other@1.2.3"}}"#,
            "expect(isDirty('x')).toBe(true);",
        ),
        (
            r#"{"devDependencies":{"@jest/globals":"^29.4.3"}}"#,
            "const isDirty = other; expect(isDirty('x')).toBe(true);",
        ),
    ] {
        let source = format!(
            "import {{ expect, test }} from '@jest/globals';
             import {{ isDirty }} from './provider';
             test('dirty case', () => {{ {body} }});",
        );
        let tree = Tree::new(&[
            ("package.json", manifest),
            ("tsconfig.json", "{}"),
            ("src/provider.ts", "export const isDirty = () => true;"),
            ("src/consumer.test.ts", &source),
        ]);
        let mut ask = request(&tree, false);
        ask.resolver.test_sources = Some(vec!["src/consumer.test.ts".to_owned()]);
        let observed = crate::typed_reply(&ask, provenance(), Version::V9).unwrap();
        assert!(
            observed.facts.direct_calls.as_ref().unwrap().is_empty(),
            "{source}"
        );
        let (symbols, _) = symbols_and_calls(&observed);
        assert_eq!(
            named_test(symbols, "dirty case").is_some(),
            body.starts_with("const")
        );
    }
}

fn symbols_and_calls(
    reply: &archkeel_facts::envelope::Reply,
) -> (
    &[archkeel_facts::Record<archkeel_facts::SymbolFact>],
    &[archkeel_facts::Record<archkeel_facts::CallFact>],
) {
    let symbols = reply
        .facts
        .sections
        .iter()
        .find_map(|section| match section {
            Section::Symbols(rows) => Some(rows.as_slice()),
            _ => None,
        })
        .unwrap();
    let calls = reply
        .facts
        .sections
        .iter()
        .find_map(|section| match section {
            Section::Calls(rows) => Some(rows.as_slice()),
            _ => None,
        })
        .unwrap();
    (symbols, calls)
}

fn named_test<'a>(
    symbols: &'a [archkeel_facts::Record<archkeel_facts::SymbolFact>],
    name: &str,
) -> Option<&'a archkeel_facts::ids::FactId> {
    symbols.iter().find_map(|symbol| match &symbol.data {
        archkeel_facts::SymbolFact::Function(call)
            if call.visibility_detail.spelling == name && call.is_test == Some(true) =>
        {
            Some(&symbol.id)
        }
        _ => None,
    })
}

#[test]
fn dotted_and_repeated_titles_keep_distinct_callers() {
    let source = "
import { test } from 'node:test';
function helper() {}
test('v1.2', () => helper());
test('v1.2', () => helper());
";
    let tree = Tree::new(&[("tsconfig.json", "{}"), ("src/version.test.ts", source)]);
    let mut ask = request(&tree, false);
    ask.resolver.test_sources = Some(vec!["src/version.test.ts".to_owned()]);
    let observed = crate::typed_reply(&ask, provenance(), Version::V9).unwrap();
    let (symbols, calls) = symbols_and_calls(&observed);
    let mut names = std::collections::BTreeSet::new();
    for symbol in symbols {
        let archkeel_facts::SymbolFact::Function(call) = &symbol.data else {
            continue;
        };
        if call.is_test == Some(true) {
            assert_eq!(
                call.qualified_name.rsplit('.').next(),
                Some(call.name.as_str())
            );
            assert_eq!(call.visibility_detail.spelling, "v1.2");
            assert!(names.insert(call.name.as_str()));
        }
    }
    assert_eq!(names.len(), 2);
    assert_eq!(observed.facts.direct_calls.as_ref().unwrap().len(), 2);
    assert_ne!(
        calls[0].data.data().source_definition_id,
        calls[1].data.data().source_definition_id,
    );
}
