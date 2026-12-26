// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::navigation::navigate;
use super::*;
use archkeel_facts::request::Request;
use archkeel_facts::Section;

#[test]
fn create_engine_callers_link_through_an_overloaded_reexport_from_a_loose_test_root() {
    let tree = Tree::new(&[
        ("src/app/__init__.py", "from .engine import create_engine\n"),
        (
            "src/app/engine.py",
            "from typing import overload\n\
             def wrap(fn): return fn\n\
             @overload\ndef create_engine(url: str) -> str: ...\n\
             @overload\ndef create_engine(url: bytes) -> bytes: ...\n\
             @wrap\ndef create_engine(url: str | bytes): return url\n",
        ),
        ("tests/provider.py", "from app import create_engine\n"),
        (
            "tests/test_engine.py",
            "from provider import create_engine\ndef test_connect(): return create_engine('sqlite://')\n",
        ),
    ]);
    let mut request: Request = serde_json::from_str(&request(&tree)).unwrap();
    request.scope.roots.extend([
        "tests/provider.py".to_owned(),
        "tests/test_engine.py".to_owned(),
    ]);
    let (reply, _) = navigate(&request, tree.scope());
    assert_eq!(reply.facts.source_call_candidates.len(), 1);
    let link = &reply.facts.source_call_candidates[0];
    assert_eq!(link.target, "app.engine.create_engine");
    let caller = reply
        .facts
        .sections
        .iter()
        .find_map(|section| {
            let Section::Calls(rows) = section else {
                return None;
            };
            rows.iter().find_map(|row| match row.payload() {
                archkeel_facts::CallFact::Calls(call) if row.fact_id() == &link.call_id => {
                    Some(call.source_scope.as_str())
                }
                _ => None,
            })
        })
        .unwrap();
    assert!(caller.ends_with("test_engine.test_connect"));
    assert!(archkeel_admission::ingest_typed(reply).is_ok());
}

#[test]
fn a_type_checking_method_can_be_a_navigation_target() {
    let tree = Tree::new(&[
        (
            "src/app/api.py",
            "from typing import TYPE_CHECKING\n\
             class ColumnOperations:\n    if TYPE_CHECKING:\n        def operate(self): ...\n",
        ),
        (
            "src/app/client.py",
            "from app.api import ColumnOperations\n\
             def compose(column: ColumnOperations): return column.operate()\n",
        ),
    ]);
    let request: Request = serde_json::from_str(&request(&tree)).unwrap();
    let (reply, _) = navigate(&request, tree.scope());
    assert!(reply.facts.source_call_candidates.iter().any(|link| {
        link.expression == "column.operate" && link.target == "app.api.ColumnOperations.operate"
    }));
    assert!(archkeel_admission::ingest_typed(reply).is_ok());
}

#[test]
fn navigation_uses_the_last_written_anchor_and_keeps_inner_calls() {
    let tree = Tree::new(&[(
        "src/app/probe.py",
        "from typing import overload

def replaced(): return 1
def replaced(): return 2
replaced()

if False:
    def branch(): return 1
else:
    def branch(): return 2
branch()

class Example:
    @overload
    def method(self, value: int) -> int: ...
    @overload
    def method(self, value: str) -> str: ...
    def method(self, value): return replaced()
Example().method(1)
",
    )]);
    let request: Request = serde_json::from_str(&request(&tree)).unwrap();
    let (reply, _) = navigate(&request, tree.scope());
    for (name, lines) in [
        ("app.probe.replaced", &[4, 4][..]),
        ("app.probe.branch", &[10]),
        ("app.probe.Example.method", &[18]),
    ] {
        let actual: Vec<_> = reply
            .facts
            .source_call_candidates
            .iter()
            .filter(|link| link.target == name)
            .map(|link| {
                reply
                    .facts
                    .evidence
                    .iter()
                    .find(|row| row.id == link.declaration_evidence)
                    .unwrap()
                    .line
            })
            .collect();
        assert_eq!(actual, lines, "{name}");
    }
    assert!(reply.facts.sections.iter().any(|section| {
        let Section::Calls(rows) = section else {
            return false;
        };
        rows.iter().any(|row| {
            matches!(row.payload(), archkeel_facts::CallFact::Calls(call)
                if call.source_scope == "app.probe.Example.method" && call.expression == "replaced")
                && reply
                    .facts
                    .source_call_candidates
                    .iter()
                    .any(|link| &link.call_id == row.fact_id())
        })
    }));
    assert!(archkeel_admission::ingest_typed(reply).is_ok());
}
