// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: the code index. The worker function runs here in this process.
use super::*;
use archkeel_facts::envelope::Dirty;
use archkeel_facts::ids::EvidenceId;
use archkeel_facts::protocol::Version;
use archkeel_facts::request::{JavaRequest, JavaSettings, Scope, SourceInput};
use archkeel_facts::Section;
use archkeel_syntax_inventory::Declaration;
use std::io::Write;

fn plan(files: &[(&str, &str)], jdk: Option<Jdk>) -> Plan {
    let own = |(path, text): &(&str, &str)| ((*path).to_owned(), (*text).to_owned());
    let sources = files.iter().map(own).collect();
    Plan { sources, jdk }
}

fn asked(plan: &Plan) -> CallAnswers {
    let reply = navigation_worker(&serde_json::to_vec(plan).unwrap());
    joined(plan, serde_json::from_slice(&reply).unwrap())
}

/// Each answer as `line callee -> path line`, or with its reason if it is open or a candidate.
fn links(files: &[(&str, &str)], jdk: Option<Jdk>) -> Vec<String> {
    let found = asked(&plan(files, jdk));
    let text = |path: &str| files.iter().find(|(name, _)| *name == path).unwrap().1;
    let line = |path: &str, at: usize| text(path)[..at].lines().count();
    let answers = found.calls.iter().map(|((path, end), answer)| {
        let callee = &text(path)[..*end];
        let word = callee.rfind(|c: char| !c.is_alphanumeric());
        let callee = &callee[word.map_or(0, |at| at + 1)..];
        let site = format!("{} {callee} -> ", line(path, *end));
        match &answer.target {
            Some((to, at)) if answer.reason.starts_with("java-analyzer names this") => {
                assert!(text(to)[*at..].starts_with(char::is_alphabetic));
                format!("{site}{to} {}", line(to, at + 1))
            }
            Some((to, at)) => format!("{site}{to} {} {}", line(to, at + 1), answer.reason),
            None => format!("{site}{}", answer.reason),
        }
    });
    answers.collect()
}

const CANDIDATE: &str = "candidate: no JDK found, and the class has several methods of this name";

#[test]
fn each_written_form_names_its_declaration() {
    let a = "package p;\n\
        class A extends q.S {\n\
          A() { this(1); }\n\
          A(int a) { super(); }\n\
          q.S field = new q.S();\n\
          void own() { inherited(); this.own(); field.inherited(); }\n\
          void chain() { new q.S().self().self(); var s = field; s.self(); }\n\
          void outside() { \"x\".trim(); new A() { void in() { own(); } }; missing(); }\n\
          Object bare() { return new q.T(); }\n\
        }\n";
    let s = "package q;\n\
        public class S {\n\
          public S() {}\n\
          public void inherited() {}\n\
          public S self() { return this; }\n\
        }\n";
    let t = "package q;\npublic class T {}\n";
    let files = [("A.java", a), ("S.java", s), ("T.java", t)];
    assert_eq!(
        links(&files, None),
        [
            format!("3 this -> A.java 4 {CANDIDATE}"),
            "4 super -> S.java 3".to_owned(),
            "5 S -> S.java 3".to_owned(),
            "6 inherited -> S.java 4".to_owned(),
            "6 own -> A.java 6".to_owned(),
            "6 inherited -> S.java 4".to_owned(),
            "7 S -> S.java 3".to_owned(),
            "7 self -> S.java 5".to_owned(),
            "7 self -> S.java 5".to_owned(),
            "7 self -> S.java 5".to_owned(),
            "8 trim -> java-analyzer names no target".to_owned(),
            format!("8 A -> A.java 3 {CANDIDATE}"),
            "8 own -> A.java 6".to_owned(),
            "8 missing -> java-analyzer names no target".to_owned(),
            // The class stands for its implicit constructor.
            "9 T -> T.java 2".to_owned(),
        ]
    );
}

/// The number of published calls of one file, and the lines of each published link: call, declaration.
fn published(
    source: &str,
    parse: impl Fn(&str) -> Result<Vec<Declaration>, String>,
) -> (usize, Vec<(i64, i64)>) {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("src")).unwrap();
    std::fs::write(root.path().join("src/A.java"), source).unwrap();
    let request = JavaRequest {
        protocol_version: Version::V17,
        source: SourceInput {
            root: root.path().to_str().unwrap().to_owned(),
            git_head: "a".repeat(40),
            dirty: Dirty::Known(false),
        },
        scope: Scope {
            roots: vec!["src".to_owned()],
            namespace: "src".to_owned(),
            exclude_test_sources: None,
        },
        resolver: JavaSettings { code_index: true },
    };
    let files = vec!["src/A.java".to_owned()];
    let resolve = |sources: BTreeMap<String, String>| {
        let sources = sources.into_iter().collect();
        Some(asked(&Plan { sources, jdk: None }))
    };
    let requests = vec![(request, &[][..])];
    let replies = archkeel_syntax_inventory::collect_parts(requests, files, None, parse, resolve);
    let facts = replies.unwrap().pop().unwrap().facts;
    let calls = facts.sections.iter().map(|section| match section {
        Section::Calls(rows) => rows.len(),
        _ => 0,
    });
    let line = |id: &EvidenceId| facts.evidence.iter().find(|at| at.id == *id).unwrap().line;
    let links = facts.source_call_candidates.iter();
    let mut links: Vec<_> = links
        .map(|link| (line(&link.call_evidence), line(&link.declaration_evidence)))
        .collect();
    links.sort_unstable();
    (calls.sum(), links)
}

#[test]
fn a_record_component_declares_a_method_that_no_source_shows() {
    let source = "package shop;\n\
        class A {\n\
          int a() { return 0; }\n\
          record R(int a) {\n\
            int f() { return a(); }\n\
            int g() { return this.a(); }\n\
          }\n\
          record P(int a) {\n\
            int a(int... x) { return 0; }\n\
            int f() { return a(); }\n\
            int g() { return this.a(); }\n\
          }\n\
          int c() { return a(); }\n\
        }\n";
    // The library names the component for the calls in `R` and `P`. No link may name another `a`.
    assert_eq!(published(source, crate::declarations), (5, vec![(13, 3)]));

    // The check sees a link to a component: it is there if the parser publishes the components.
    let with_components = |text: &str| -> Result<Vec<Declaration>, String> {
        let mut found = Vec::new();
        for item in crate::declarations(text)? {
            let record = match &item {
                Declaration::Class { name, .. } if text[name.end..].starts_with("(int a)") => {
                    Some(name.clone())
                }
                _ => None,
            };
            found.push(item);
            found.extend(record.map(|owner| {
                let at = owner.end + "(int ".len();
                Declaration::Method {
                    name: at..at + 1,
                    owner,
                    end: at + 1,
                }
            }));
        }
        Ok(found)
    };
    let linked = vec![(5, 4), (6, 4), (10, 8), (11, 8), (13, 3)];
    assert_eq!(published(source, with_components), (5, linked));
}

#[test]
fn main_code_never_links_to_test_code() {
    // javac compiles `src/main` without `src/test`, so `Stock` is `o.Stock` there.
    let files = [
        (
            "src/main/java/p/A.java",
            "package p;\nimport o.*;\nclass A { Stock s; void k() { s.take(); } }\n",
        ),
        (
            "src/main/java/o/Stock.java",
            "package o;\npublic class Stock {\n public void take() {} }\n",
        ),
        (
            "src/test/java/p/Stock.java",
            "package p;\nclass Stock { void take() {} }\nclass T { A a; void t(Stock s) { s.take(); a.k(); } }\n",
        ),
    ];
    assert_eq!(
        links(&files, None),
        [
            "3 take -> src/main/java/o/Stock.java 3",
            "3 take -> src/test/java/p/Stock.java 2",
            "3 k -> src/main/java/p/A.java 3",
        ]
    );
}

/// A class file with a name, a supertype and no members.
fn class_file(name: &str, supertype: Option<&str>) -> Vec<u8> {
    let mut bytes = vec![0xCA, 0xFE, 0xBA, 0xBE, 0, 0, 0, 52, 0, 5];
    for (index, text) in [(2, name), (4, supertype.unwrap_or("x"))] {
        bytes.extend([7, 0, index, 1, 0, u8::try_from(text.len()).unwrap()]);
        bytes.extend(text.as_bytes());
    }
    let parent = if supertype.is_some() { 3 } else { 0 };
    bytes.extend([0, 0x21, 0, 1, 0, parent, 0, 0, 0, 0, 0, 0, 0, 0]);
    bytes
}

#[test]
fn a_jdk_selects_the_overload_and_a_bad_or_missing_one_gives_candidates() {
    let source = "class A {\n\
        void m(Object o) {}\n\
        void m(String s) {}\n\
        void n() { m(\"s\"); m(this); }\n\
        }\n";
    let files = [("A.java", source)];
    let folder = tempfile::tempdir().unwrap();
    let object = class_file("java/lang/Object", None);
    let string = class_file("java/lang/String", Some("java/lang/Object"));
    let write = |name: &str, string: &[u8]| {
        let image = folder.path().join(name);
        let mut jar = zip::ZipWriter::new(std::fs::File::create(&image).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        for (name, bytes) in [("Object", &object[..]), ("String", string)] {
            jar.start_file(format!("java/lang/{name}.class"), options)
                .unwrap();
            jar.write_all(bytes).unwrap();
        }
        jar.finish().unwrap();
        image
    };
    let image = write("rt.jar", &string);
    // One class of a newer JDK: its first constant has a kind that no reader knows.
    let mut unknown = string.clone();
    (unknown[7], unknown[10]) = (200, 99);
    let newer = write("newer.jar", &unknown);
    let jdk = |image: &Path| {
        let version = "1.8.0_402".to_owned();
        let image = image.to_owned();
        Some(Jdk { version, image })
    };
    assert_eq!(
        links(&files, jdk(&image)),
        ["4 m -> A.java 3", "4 m -> A.java 2"]
    );
    let exact = asked(&plan(&files, jdk(&image)));
    assert_eq!(exact.producer, format!("{PRODUCER} with JDK 1.8.0_402"));
    assert!(exact.limitations.is_empty());

    let modules = folder.path().join("modules");
    std::fs::write(&modules, [0xDA, 0xDA, 0xFE, 0xCA, 1, 2, 3]).unwrap();
    let broken = folder.path().join("broken.jar");
    std::fs::write(&broken, "no archive").unwrap();
    for bad in [
        None,
        jdk(&modules),
        jdk(&broken),
        jdk(&newer),
        jdk(folder.path()),
    ] {
        let named = bad.is_some();
        let found = asked(&plan(&files, bad));
        assert_eq!(found.producer, format!("{PRODUCER} without a JDK"));
        assert_eq!(
            found.limitations[0],
            "No JDK found. Targets of overloaded methods are candidates. \
             Install a JDK or set JAVA_HOME for exact targets."
        );
        assert_eq!(found.limitations.len(), 1 + usize::from(named));
        assert_eq!(found.calls.len(), 2);
        assert!(found.calls.values().all(|call| call.reason == CANDIDATE));
    }
}

#[test]
fn a_failed_worker_leaves_every_call_open_and_names_the_cause() {
    let found = answers(BTreeMap::new(), &[], None);
    assert!(found.calls.is_empty());
    assert_eq!(
        found.limitations,
        ["Java navigation failed: no worker command"]
    );
    let reply = navigation_worker(b"no plan");
    let failed: Result<Worked, String> = serde_json::from_slice(&reply).unwrap();
    assert!(failed.is_err_and(|why| why.starts_with("cannot read the plan: ")));
}

#[test]
fn the_producer_names_the_pinned_revision() {
    let manifest = include_str!("../../Cargo.toml");
    let short = PRODUCER.strip_prefix("java-analyzer ").unwrap();
    let pins: Vec<_> = manifest
        .lines()
        .filter(|line| line.contains("git = "))
        .collect();
    assert_eq!(pins.len(), 4);
    assert!(pins
        .iter()
        .all(|pin| pin.contains(&format!("rev = \"{short}"))));
}
