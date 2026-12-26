// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Calls through re-exports and callable fields (#3047).

use super::navigation::navigate;
use super::*;
use archkeel_facts::request::Request;
use archkeel_facts::{FactData, Section};

const CLIENT: &str = "import app
from app import get as load
class Match:
    def __call__(self): pass
class Client:
    match: Match = Match()
    def run(self): self.match()
def one(): app.get()
def two(): app.fetch()
def three(): load()
";

fn collected() -> Reply {
    let tree = Tree::new(&[
        (
            "src/app/__init__.py",
            "from .api import get, get as fetch\n__all__ = [\"get\", \"fetch\"]\n",
        ),
        ("src/app/api.py", "def get(): pass\ndef put(): pass\n"),
        ("src/app/client.py", CLIENT),
    ]);
    let request: Request = serde_json::from_str(&request(&tree)).unwrap();
    navigate(&request, tree.scope()).0
}

#[test]
fn a_reexport_links_to_its_definition_and_a_field_stays_a_written_call() {
    let reply = collected();
    assert_eq!(crate::run::check(&reply.facts), Ok(()));
    let links: Vec<_> = reply
        .facts
        .source_call_candidates
        .iter()
        .map(|link| (link.expression.as_str(), link.target.as_str()))
        .collect();
    for link in [
        ("app.get", "app.api.get"),
        ("app.fetch", "app.api.get"),
        ("load", "app.api.get"),
    ] {
        assert!(links.contains(&link), "{link:?} is not in {links:?}");
    }
    assert!(!links
        .iter()
        .any(|(expression, _)| *expression == "self.match"));
    assert!(reply.facts.sections.iter().any(|section| {
        matches!(section, Section::Calls(rows) if rows.iter().any(|row| matches!(
            row.payload(), archkeel_facts::CallFact::Calls(call) if call.expression == "self.match"
        )))
    }));
}

/// `put` is a real definition of the same module, with its own evidence. Only the re-export route
/// shows that the written name is not `put`.
#[test]
fn a_reexport_cannot_borrow_another_definition() {
    let original = collected();
    let put = original
        .facts
        .sections
        .iter()
        .filter_map(|section| match section {
            Section::Symbols(rows) => Some(rows),
            _ => None,
        })
        .flatten()
        .find(|row| row.payload().fields().qualified_name == Some("app.api.put"))
        .unwrap();
    for (expression, line) in [("app.get", 8), ("app.fetch", 9)] {
        let mut forged = original.clone();
        let link = forged
            .facts
            .source_call_candidates
            .iter_mut()
            .find(|link| link.expression == expression)
            .unwrap();
        link.target = "app.api.put".to_owned();
        link.declaration_id = put.fact_id().clone();
        link.declaration_evidence = put.evidence_ids[0].clone();
        assert!(archkeel_admission::ingest_typed(forged.clone()).is_ok());
        assert_eq!(
            crate::run::check(&forged.facts),
            Err(format!(
                "invalid source navigation binding: src/app/client.py:{line}: `{expression}` to `app.api.put`"
            ))
        );
    }
}
