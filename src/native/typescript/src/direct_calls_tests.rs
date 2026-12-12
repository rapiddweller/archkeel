// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_facts::envelope::SectionName;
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
