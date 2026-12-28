// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: the Java collector. The join reads places only, so this parser reports fixed ranges.
use super::calls::Place;
use super::*;
use archkeel_facts::envelope::Dirty;
use archkeel_facts::protocol::Version;
use archkeel_facts::request::{JavaSettings, SourceInput};
use archkeel_facts::{FactData, Section};

// Class `A` at 0, method `m` at 2, a call `x.f` in it at 4 and a call `g` outside it at 10.
const SOURCE: &str = "A m x.f() g()\n";

fn parse(_: &str) -> Result<Vec<Declaration>, String> {
    let call = |callee: std::ops::Range<usize>, caller| Declaration::Call {
        site: callee.start..callee.end + 2,
        callee,
        caller,
    };
    Ok(vec![
        Declaration::Class {
            name: 0..1,
            kind: archkeel_facts::vocab::ClassKind::Class,
            owner: None,
        },
        Declaration::Method {
            name: 2..3,
            owner: 0..1,
            end: 9,
        },
        call(4..7, Some(2..3)),
        call(10..11, None),
    ])
}

fn reason(row: &archkeel_facts::Record<CallFact>) -> Option<String> {
    match row.payload() {
        CallFact::Calls(data) => data.reason.clone(),
        _ => None,
    }
}

/// Two parts with one file each. Return `link target | reason, reason` and the limitations of each.
fn parts(answers: Option<Vec<(Place, CallAnswer)>>, code_index: bool) -> Vec<(String, usize)> {
    let root = tempfile::tempdir().unwrap();
    let mut requests = Vec::new();
    for part in ["a", "b"] {
        std::fs::create_dir(root.path().join(part)).unwrap();
        std::fs::write(root.path().join(part).join("A.java"), SOURCE).unwrap();
        let request: Request<JavaSettings> = Request {
            protocol_version: Version::V17,
            source: SourceInput {
                root: root.path().to_str().unwrap().to_owned(),
                git_head: "a".repeat(40),
                dirty: Dirty::Known(false),
            },
            scope: Scope {
                roots: vec![part.to_owned()],
                namespace: part.to_owned(),
                exclude_test_sources: None,
            },
            resolver: JavaSettings { code_index },
        };
        requests.push((request, &[][..]));
    }
    let candidates = vec!["a/A.java".to_owned(), "b/A.java".to_owned()];
    let replies = collect_parts(requests, candidates, None, parse, |sources| {
        assert_eq!(sources.len(), 2);
        assert_eq!(sources["b/A.java"], SOURCE);
        answers.map(|calls| CallAnswers {
            producer: "tool 1".to_owned(),
            calls: calls.into_iter().collect(),
            limitations: vec!["limit".to_owned()],
        })
    });
    let described = |reply: Reply| {
        let facts = reply.facts;
        let mut reasons = Vec::new();
        let mut declared = Vec::new();
        for section in &facts.sections {
            match section {
                Section::Calls(rows) => reasons.extend(rows.iter().filter_map(reason)),
                Section::Symbols(rows) => declared.extend(rows.iter().map(|row| {
                    let name = row.payload().fields().qualified_name;
                    (row.fact_id().clone(), name.unwrap().to_owned())
                })),
                _ => {}
            }
        }
        let mut targets = facts.source_call_candidates.iter();
        assert!(targets
            .all(|link| declared.contains(&(link.declaration_id.clone(), link.target.clone()))));
        let links: Vec<_> = facts
            .source_call_candidates
            .iter()
            .map(|link| format!("{} -> {}", link.expression, link.target))
            .collect();
        (
            format!("{} | {}", links.join(", "), reasons.join(", ")),
            facts.coverage.source_call_limitations.len(),
        )
    };
    replies.unwrap().into_iter().map(described).collect()
}

fn answer(path: &str, end: usize, target: Option<(&str, usize)>) -> (Place, CallAnswer) {
    let target = target.map(|(path, at)| (path.to_owned(), at));
    let reason = if target.is_some() { "found" } else { "open" };
    ((path.to_owned(), end), CallAnswer { target, reason })
}

#[test]
fn an_answer_links_only_an_exact_place_to_a_declaration_of_the_part() {
    let answers = vec![
        answer("a/A.java", 7, Some(("a/A.java", 2))),
        answer("a/A.java", 11, None),
        // The class stands for its implicit constructor.
        answer("b/A.java", 7, Some(("b/A.java", 0))),
        // Another part, and a call place that no parser reported.
        answer("b/A.java", 11, Some(("a/A.java", 2))),
        answer("b/A.java", 6, Some(("b/A.java", 2))),
    ];
    let unpublished = "the target is no published declaration of this part";
    assert_eq!(
        parts(Some(answers), true),
        [
            ("x.f -> a.A.A.m | found, open".to_owned(), 1),
            (format!("x.f -> b.A.A | found, {unpublished}"), 1),
        ]
    );
}

#[test]
fn a_call_without_an_answer_stays_open() {
    let open = "the call resolver gave no answer";
    let none = "no call resolver ran";
    let both = |reason: &str, limits| vec![(format!(" | {reason}, {reason}"), limits); 2];
    assert_eq!(parts(Some(Vec::new()), true), both(open, 1));
    assert_eq!(parts(None, true), both(none, 0));
    // A scan without the code index asks no resolver and keeps no call.
    assert_eq!(parts(None, false), vec![(" | ".to_owned(), 0); 2]);
}
