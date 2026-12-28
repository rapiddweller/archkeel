// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use std::collections::BTreeMap;

use archkeel_facts::envelope::FileFact;
use archkeel_facts::identity::sha256_hex;
use serde_json::json;

use super::*;
use crate::discover::{Problem, Source};
use crate::import_survey::is_blank;
use crate::parse::DartParser;

struct Built {
    inputs: Vec<Input>,
    files: Vec<FileFact>,
    gaps: Vec<Record<GapFact>>,
    evidence: Vec<Evidence>,
}

fn source(rel_path: &str, module: &str, content: &str) -> Source {
    Source {
        is_test: false,
        rel_path: rel_path.to_owned(),
        module: module.to_owned(),
        content: content.as_bytes().to_vec(),
        digest: sha256_hex(content.as_bytes()),
    }
}

fn discovery(sources: Vec<Source>, problems: Vec<Problem>) -> Discovery {
    Discovery {
        excluded: Vec::new(),
        sources,
        package_name: "shop".to_owned(),
        package_dir: String::new(),
        pubspec_digest: Some("d".repeat(64)),
        problems,
        package_files: Vec::new(),
    }
}

fn build(discovery: &Discovery) -> Built {
    let mut parser = DartParser::new().unwrap();
    let syntax: Vec<_> = discovery
        .sources
        .iter()
        .map(|source| parser.directives(&source.content).syntax)
        .collect();
    let mut evidence = BTreeMap::new();
    let inputs = inputs(discovery);
    let mut gaps = BTreeMap::new();
    for (source, parsed) in discovery.sources.iter().zip(&syntax) {
        for (span, kind, message) in parse_gaps(parsed) {
            let cited = cite(&mut evidence, source, span);
            let (id, record) = gap(&source.rel_path, span.line, kind, message, Some(cited));
            gaps.entry(id).or_insert(record);
        }
    }
    discovery_gaps(discovery, &mut evidence, &mut gaps);
    let files = discovery
        .sources
        .iter()
        .zip(&syntax)
        .filter(|(_, parsed)| parsed.first_error.is_none())
        .map(|(source, _)| {
            let id = file_evidence(&mut evidence, &source.rel_path, &source.content);
            FileFact::of(
                (&source.rel_path, &source.module),
                is_blank(&source.content),
                None,
                id,
                archkeel_facts::envelope::Publication::ImportsOnly,
            )
        })
        .collect();
    Built {
        inputs,
        files,
        gaps: gaps.into_values().collect(),
        evidence: evidence.into_values().collect(),
    }
}

#[test]
fn a_file_fact_cites_its_first_line_or_line_zero() {
    let sources = vec![
        source("lib/a.dart", "shop.a", "class A {}  \n// x"),
        source("lib/b.dart", "shop.b", "\nclass B {}"),
        source("lib/c.dart", "shop.c", " \n\t"),
    ];
    let built = build(&discovery(sources, Vec::new()));
    let files = serde_json::to_value(&built.files).unwrap();
    assert_eq!(files[0]["module"], json!("shop.a"));
    assert_eq!(files[0]["package"], json!("shop"));
    assert_eq!(files[0]["blank"], json!(false));
    assert_eq!(files[2]["blank"], json!(true));
    let evidence = serde_json::to_value(&built.evidence).unwrap();
    let excerpts: Vec<(&str, i64)> = built
        .evidence
        .iter()
        .map(|item| (item.excerpt.as_str(), item.line))
        .collect();
    assert!(excerpts.contains(&("class A {}", 1)), "{evidence}");
    assert!(excerpts.contains(&("", 0)), "{evidence}");
    let paths: Vec<&str> = built
        .inputs
        .iter()
        .map(|input| input.path.as_str())
        .collect();
    assert_eq!(
        paths,
        ["lib/a.dart", "lib/b.dart", "lib/c.dart", "pubspec.yaml"]
    );
}

#[test]
fn a_problem_is_an_unknown_gap_at_line_one_of_its_path() {
    let found = Problem {
        path: "lib/link.dart".to_owned(),
        kind: archkeel_facts::vocab::ExceptionName::DartSourceLink,
        message: "source file is a symlink".to_owned(),
    };
    let built = build(&discovery(Vec::new(), vec![found.clone(), found]));
    assert_eq!(built.gaps.len(), 1, "one problem gives one gap");
    let gap = serde_json::to_value(&built.gaps[0]).unwrap();
    assert_eq!(gap["kind"], json!("DartSourceLink"));
    assert_eq!(gap["area"], json!("analysis_coverage"));
    assert_eq!(gap["evidence_class"], json!("UNKNOWN"));
    assert_eq!(
        gap["title"],
        json!("lib/link.dart:1 could not be analyzed: source file is a symlink")
    );
    assert_eq!(gap["subjects"], json!(["lib/link.dart:1"]));
    assert_eq!(gap["evidence_ids"], json!([]));
    assert_eq!(
        gap["data"],
        json!({"file": "lib/link.dart", "line": 1, "message": "source file is a symlink"})
    );
}

#[test]
fn the_inputs_are_sorted_by_path_also_after_pubspec_yaml() {
    let sources = vec![
        source("test/a_test.dart", "shop.a_test", ""),
        source("lib/a.dart", "shop.a", ""),
    ];
    let built = build(&discovery(sources, Vec::new()));
    let paths: Vec<&str> = built
        .inputs
        .iter()
        .map(|input| input.path.as_str())
        .collect();
    assert_eq!(paths, ["lib/a.dart", "pubspec.yaml", "test/a_test.dart"]);
}

#[test]
fn a_syntax_error_removes_the_file_fact_and_gives_a_gap_at_the_first_error() {
    let sources = vec![
        source("lib/a.dart", "shop.a", "class A {}\n"),
        source("lib/broken.dart", "shop.broken", "class A {}\nclass {\n"),
        source("lib/mixin.dart", "shop.mixin", "mixin M on A {}\n"),
    ];
    let built = build(&discovery(sources, Vec::new()));
    let files: Vec<&str> = built.files.iter().map(|f| f.rel_path.as_str()).collect();
    assert_eq!(files, ["lib/a.dart", "lib/mixin.dart"]);
    let gaps = serde_json::to_value(&built.gaps).unwrap();
    let mut kinds: Vec<(String, String)> = gaps
        .as_array()
        .unwrap()
        .iter()
        .map(|gap| (gap["kind"].to_string(), gap["subjects"][0].to_string()))
        .collect();
    kinds.sort();
    assert_eq!(
        kinds,
        [
            (
                "\"SyntaxError\"".to_owned(),
                "\"lib/broken.dart:2\"".to_owned()
            ),
            (
                "\"UnsupportedDeclaration\"".to_owned(),
                "\"lib/mixin.dart:1\"".to_owned()
            ),
        ]
    );
    let syntax = gaps
        .as_array()
        .unwrap()
        .iter()
        .find(|gap| gap["kind"] == json!("SyntaxError"))
        .unwrap();
    assert_eq!(
        syntax["data"]["message"],
        json!("syntax errors prevent complete source facts")
    );
    let cited = syntax["evidence_ids"][0].as_str().unwrap();
    let evidence = built
        .evidence
        .iter()
        .find(|e| e.id.as_str() == cited)
        .unwrap();
    assert_eq!((evidence.line, evidence.excerpt.is_empty()), (2, false));
}

#[test]
fn a_source_that_is_not_utf8_gives_an_encoding_gap_and_a_syntax_gap() {
    let mut latin = source("lib/latin.dart", "shop.latin", "");
    latin.content = b"// caf\xe9\nclass C {}\n".to_vec();
    let built = build(&discovery(vec![latin], Vec::new()));
    assert!(built.files.is_empty());
    let gaps = serde_json::to_value(&built.gaps).unwrap();
    let mut kinds: Vec<String> = gaps
        .as_array()
        .unwrap()
        .iter()
        .map(|gap| gap["kind"].as_str().unwrap().to_owned())
        .collect();
    kinds.sort();
    assert_eq!(kinds, ["SyntaxError", "invalid_encoding"]);
}

#[test]
fn is_blank_uses_dart_spec_whitespace_only() {
    assert!(is_blank(b" \t\n\r"));
    assert!(is_blank(b""));
    assert!(!is_blank(b"\x0c\n"));
    assert!(!is_blank(b"\x0b"));
    assert!(!is_blank("\u{a0}".as_bytes()));
}
