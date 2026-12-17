// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: Explorer reads the navigation candidates. Each fixture is a small workspace on disk.

use std::collections::BTreeMap;

use archkeel_facts::data::CallData;
use archkeel_facts::envelope::{Dirty, Profile, Provenance, SourceCallCandidate};
use archkeel_facts::nested::{NavigationBinding, NavigationTrust};
use archkeel_facts::protocol::Version;
use archkeel_facts::request::{RustAnalyzer, RustRequest, RustSettings, Scope, SourceInput};
use archkeel_facts::{CommonData, SymbolFact};
use archkeel_source::test_tree::Tree;

use super::{Outcome, PRODUCER};
use crate::collect::collect;
use crate::reply::Collected;

const WORKSPACE: &str = "[workspace]\nmembers = [\"base\", \"app\"]\n";
const BASE: &str = "[package]\nname = \"base-crate\"\nedition = \"2021\"\n";
const APP: &str = "[package]\nname = \"app\"\nedition = \"2021\"\n\
    [dependencies]\nbase = { path = \"../base\", package = \"base-crate\" }\n";
const BASE_LIB: &str = "pub struct Reader;
impl Reader {
    pub fn read(&self) -> u8 { self.item() }
    fn item(&self) -> u8 { 1 }
}
pub trait Shape { fn area(&self) -> u8; }
pub struct Square;
impl Shape for Square { fn area(&self) -> u8 { 4 } }
pub struct Circle;
impl Shape for Circle { fn area(&self) -> u8 { 3 } }
pub fn measure(shape: &dyn Shape) -> u8 { shape.area() }
pub fn helper() -> u8 { 2 }
";
const APP_MAIN: &str = "use base::{helper, Reader};
mod local;
fn main() {
    let reader = Reader;
    let _ = reader.read();
    let _ = (helper, || helper());
    let _ = local::run();
    let _ = missing();
    let _ = Some(1).map(|x| x);
}
";
const APP_LOCAL: &str = "pub fn run() -> u8 { base::measure(&base::Square) }\n";

fn files() -> Vec<(&'static str, &'static str)> {
    vec![
        ("crates/Cargo.toml", WORKSPACE),
        ("crates/base/Cargo.toml", BASE),
        ("crates/base/src/lib.rs", BASE_LIB),
        ("crates/app/Cargo.toml", APP),
        ("crates/app/src/main.rs", APP_MAIN),
        ("crates/app/src/local.rs", APP_LOCAL),
    ]
}

fn index(files: &[(&str, &str)], analyzer: Option<RustAnalyzer>) -> Collected {
    let root = Tree::new(files);
    let request = RustRequest {
        protocol_version: Version::V17,
        source: SourceInput {
            root: root.path(),
            git_head: "a".repeat(40),
            dirty: Dirty::Known(false),
        },
        scope: Scope {
            roots: vec!["crates".to_owned()],
            namespace: "ns".to_owned(),
            exclude_test_sources: Some(false),
        },
        resolver: RustSettings {
            code_index: true,
            analyzer,
        },
    };
    let provenance = Provenance::native(Profile::Rust, ("1", "d"), ("1.88.0", "1.88"));
    collect(&request, provenance, None, None, &[])
}

fn calls(facts: &Collected) -> BTreeMap<String, &CallData> {
    facts
        .calls
        .iter()
        .map(|row| (row.fact_id().as_str().to_owned(), row.payload().data()))
        .collect()
}

fn names(facts: &Collected) -> Vec<(String, String)> {
    let calls = calls(facts);
    let mut found: Vec<_> = facts
        .navigation
        .iter()
        .map(|c| {
            (
                calls[c.call_id.as_str()].expression.clone(),
                c.target.clone(),
            )
        })
        .collect();
    found.sort();
    found
}

fn reason<'a>(facts: &'a Collected, expression: &str) -> Vec<&'a str> {
    facts
        .calls
        .iter()
        .map(|row| row.payload().data())
        .filter(|data| data.expression == expression)
        .filter_map(|data| data.reason.as_deref())
        .collect()
}

#[test]
fn nested_calls_do_not_borrow_the_outer_caller() {
    use archkeel_facts::nullable::Nullable;
    let text = "fn helper() {}\nfn outer() { let _ = || || helper();\n\
        let _ = async { helper(); }; fn local() { helper(); } }\n\
        pub struct T;\nimpl T { fn run(&self) { helper(); trait Inner { fn nested(); } helper(); } }\n\
        trait Action { fn act(&self) { helper(); struct U; impl U { fn nested() {} } helper(); } }\n";
    let facts = index(
        &[("crates/Cargo.toml", BASE), ("crates/src/lib.rs", text)],
        None,
    );
    let mut owners = Vec::new();
    for row in &facts.calls {
        let Nullable::Value(id) = &row.payload().data().source_definition_id else {
            continue;
        };
        let mut chain = Vec::new();
        let mut next = Some(id);
        while let Some(id) = next {
            let symbol = facts.symbols.iter().find(|s| s.fact_id() == id).unwrap();
            let (name, parent) = match symbol.payload() {
                SymbolFact::Function(f) => (f.name.as_str(), f.lexical_parent_id.as_ref()),
                SymbolFact::Method(m) => (m.name.as_str(), None),
                _ => ("unexpected caller", None),
            };
            chain.push(name);
            assert!(chain.len() <= 3);
            next = parent;
        }
        owners.push(chain.join("/"));
    }
    owners.sort_unstable();
    assert_eq!(facts.calls.len(), 7);
    let nested = "<closure@2:24>/<closure@2:21>/outer";
    assert_eq!(owners, [nested, "act", "act", "run", "run"]);
}

#[test]
fn without_selection_the_index_has_no_navigation_candidates() {
    let facts = index(&files(), None);
    assert!(facts.navigation.is_empty());
    assert!(facts.navigation_limitations.is_empty());
    assert!(facts.calls.iter().all(|row| !row
        .payload()
        .data()
        .reason
        .as_deref()
        .unwrap_or("")
        .contains(PRODUCER)));
}

#[test]
fn written_calls_link_to_scanned_definitions_without_a_compiler_binding() {
    let facts = index(&files(), NO_SYSROOT);
    assert_eq!(
        names(&facts),
        [
            // A `dyn` call names the trait declaration, not a runtime implementation.
            ("area", "ns.base_crate.Shape.area"),
            ("base::measure", "ns.base_crate.measure"),
            ("helper", "ns.base_crate.helper"),
            ("item", "ns.base_crate.Reader.item"),
            ("local::run", "ns.app.local.run"),
            ("read", "ns.base_crate.Reader.read"),
        ]
        .map(|(call, target)| (call.to_owned(), target.to_owned())),
        "{:#?}",
        facts.navigation
    );
    for candidate in &facts.navigation {
        assert_eq!(candidate.trust, NavigationTrust::Linked);
        assert_eq!(
            candidate.binding,
            NavigationBinding::Analyzer {
                producer: PRODUCER.to_owned()
            }
        );
    }
    // Navigation never becomes a compiler or written-target binding.
    assert!(facts.calls.iter().all(|row| {
        let data = row.payload().data();
        data.compiler_target.is_none() && data.written_target.is_none()
    }));
}

#[test]
fn each_call_without_one_candidate_names_its_outcome() {
    let facts = index(&files(), NO_SYSROOT);
    let none = format!("no compiler call evidence; {PRODUCER}: no definition");
    assert_eq!(reason(&facts, "missing"), [none.as_str()]);
    // Without `std` sources, `Option::map` has no definition. A limitation names the missing
    // library; the analyzer adds no gap, so no verdict changes.
    assert_eq!(reason(&facts, "map"), [none.as_str()]);
    assert_eq!(facts.navigation_limitations, [super::NO_LIBRARY]);
    assert_eq!(facts.gaps, index(&files(), None).gaps);
    let exact = "no compiler call evidence";
    assert_eq!(reason(&facts, "helper"), [exact]);
}

#[test]
fn candidates_point_at_the_definition_records_and_their_evidence() {
    let facts = index(&files(), NO_SYSROOT);
    let symbols: BTreeMap<_, _> = facts
        .symbols
        .iter()
        .map(|row| (row.fact_id().clone(), row))
        .collect();
    let calls = calls(&facts);
    for candidate in &facts.navigation {
        let SourceCallCandidate {
            call_id,
            declaration_id,
            declaration_evidence,
            call_evidence,
            ..
        } = candidate;
        let symbol = symbols[declaration_id];
        assert!(matches!(
            symbol.payload(),
            SymbolFact::Function(_) | SymbolFact::Method(_)
        ));
        assert_eq!(symbol.evidence_ids.first(), Some(declaration_evidence));
        let call = facts
            .calls
            .iter()
            .find(|row| row.fact_id() == call_id)
            .unwrap();
        assert_eq!(call.evidence_ids.first(), Some(call_evidence));
        assert_eq!(calls[call_id.as_str()].expression, candidate.expression);
    }
}

#[test]
fn two_runs_give_the_same_candidates() {
    let first = index(&files(), NO_SYSROOT);
    let second = index(&files(), NO_SYSROOT);
    assert_eq!(first.navigation, second.navigation);
    assert_eq!(first.calls, second.calls);
}

#[test]
fn the_producer_names_the_pinned_version() {
    let manifest = include_str!("../../../../../Cargo.toml");
    let version = PRODUCER.strip_prefix("rust-analyzer ").unwrap();
    assert!(manifest.contains(&format!("ra_ap_ide = \"={version}\"")));
}

#[test]
fn only_one_scanned_definition_and_nothing_else_is_one_candidate() {
    assert_eq!(Outcome::of(1, 1, 0), None);
    assert_eq!(Outcome::of(0, 0, 0), Some(Outcome::NoDefinition));
    assert_eq!(Outcome::of(0, 0, 2), Some(Outcome::OutsideScan));
    assert_eq!(Outcome::of(0, 1, 0), Some(Outcome::NotScannedDefinition));
    assert_eq!(Outcome::of(2, 2, 0), Some(Outcome::Several));
    // A scanned definition next to one in `std` or a tuple struct is not one candidate.
    assert_eq!(Outcome::of(1, 1, 1), Some(Outcome::Several));
    assert_eq!(Outcome::of(1, 2, 0), Some(Outcome::Several));
}

/// A worker that fails leaves the scan as it is without the analyzer, and names the cause.
#[cfg(unix)]
#[test]
fn a_failed_worker_is_a_limitation_and_the_scan_continues() {
    let worker = ["sh", "-c", "cat >/dev/null; echo boom >&2; exit 3"].map(str::to_owned);
    let failed = index(
        &files(),
        Some(RustAnalyzer {
            library: None,
            worker: Some(worker.to_vec()),
        }),
    );
    let off = index(&files(), None);
    assert!(failed.navigation.is_empty());
    assert_eq!(
        failed.navigation_limitations,
        ["Rust navigation failed: the worker stopped (exit status: 3): boom"]
    );
    assert_eq!(failed.gaps, off.gaps);
    assert_eq!(failed.calls, off.calls);
}

#[test]
fn the_worker_entry_answers_an_error_for_a_bad_plan() {
    let reply = |input: &[u8]| {
        serde_json::from_slice::<Result<super::Worked, String>>(&super::navigation_worker(input))
            .unwrap()
    };
    assert!(reply(b"not json")
        .unwrap_err()
        .starts_with("cannot read the plan: "));
    let relative = br#"{"root":"relative","library":null,"files":[],"crates":[]}"#;
    assert_eq!(
        reply(relative),
        Err("rust-analyzer needs an absolute scan root".to_owned())
    );
}

/// Collect with the real answers of rust-analyzer for this fixture, after `change`.
#[cfg(unix)]
fn with_answers(name: &str, change: impl FnOnce(&mut super::query::Answer)) -> Collected {
    let dir = std::env::temp_dir().join(format!("archkeel-analyzer-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let plan = dir.join("plan.json");
    let reply = dir.join("reply.json");
    let shell = |script: String| Some(vec!["sh".to_owned(), "-c".to_owned(), script]);
    let capture = format!("cat > '{}'; exit 1", plan.display());
    index(
        &files(),
        Some(RustAnalyzer {
            library: None,
            worker: shell(capture),
        }),
    );
    let answered = super::navigation_worker(&std::fs::read(&plan).unwrap());
    let mut worked: super::Worked = serde_json::from_slice::<Result<_, String>>(&answered)
        .unwrap()
        .unwrap();
    let helper = worked
        .answers
        .iter_mut()
        .find(|answer| answer.local.iter().any(|(_, name)| name == "helper"))
        .unwrap();
    change(helper);
    std::fs::write(
        &reply,
        serde_json::to_vec(&Ok::<_, String>(&worked)).unwrap(),
    )
    .unwrap();
    let answer = format!("cat >/dev/null; cat '{}'", reply.display());
    let facts = index(
        &files(),
        Some(RustAnalyzer {
            library: None,
            worker: shell(answer),
        }),
    );
    std::fs::remove_dir_all(dir).unwrap();
    facts
}

/// One scanned definition next to a definition that no candidate can name is not a unique link.
#[cfg(unix)]
#[test]
fn one_scanned_definition_next_to_another_definition_gives_no_candidate() {
    let unchanged = with_answers("same", |_| {});
    assert_eq!(
        names(&unchanged),
        names(&index(
            &files(),
            Some(RustAnalyzer {
                library: None,
                worker: None
            })
        ))
    );
    assert!(names(&unchanged)
        .iter()
        .any(|(expression, _)| expression == "helper"));
    let several = format!("no compiler call evidence; {PRODUCER}: several definitions");
    let outside = with_answers("outside", |answer| answer.outside += 1);
    let local = with_answers("local", |answer| {
        answer.local.push((
            ("crates/base/src/lib.rs".to_owned(), 1, 0),
            "Reader".to_owned(),
        ));
    });
    for facts in [&outside, &local] {
        assert_eq!(reason(facts, "helper"), [several.as_str()]);
        let expected: Vec<_> = names(&unchanged)
            .into_iter()
            .filter(|(expression, _)| expression != "helper")
            .collect();
        assert_eq!(names(facts), expected);
    }
}

/// A `rust-src` without `alloc` loads no standard library, and the local calls still link.
#[test]
fn a_partial_standard_library_leaves_the_local_links() {
    let library = std::env::temp_dir().join(format!(
        "archkeel-analyzer-{}-core-only",
        std::process::id()
    ));
    std::fs::create_dir_all(library.join("core/src")).unwrap();
    std::fs::write(library.join("core/src/lib.rs"), "pub mod marker {}\n").unwrap();
    let partial = index(
        &files(),
        Some(RustAnalyzer {
            library: Some(library.to_string_lossy().into_owned()),
            worker: None,
        }),
    );
    std::fs::remove_dir_all(&library).unwrap();
    let none = index(
        &files(),
        Some(RustAnalyzer {
            library: None,
            worker: None,
        }),
    );
    assert_eq!(names(&partial), names(&none));
    assert_eq!(partial.navigation_limitations, [super::NO_LIBRARY]);
}

const NO_SYSROOT: Option<RustAnalyzer> = Some(RustAnalyzer {
    library: None,
    worker: None,
});

/// A path dependency outside the scan is not the scanned crate of the same name: rust-analyzer
/// links no call into that crate.
#[test]
fn a_dependency_outside_the_scan_is_not_the_scanned_crate_of_its_name() {
    let outside = "[package]\nname = \"app\"\nedition = \"2021\"\n\
        [dependencies]\nbase-crate = { path = \"../../external/base\" }\n";
    let mut moved = files();
    moved.retain(|(path, _)| *path != "crates/app/Cargo.toml");
    moved.push(("crates/app/Cargo.toml", outside));
    let facts = index(&moved, NO_SYSROOT);
    // The app calls `helper` and `read` in the dependency; calls inside `base` stay linked.
    let into_dependency = |facts: &Collected| {
        names(facts)
            .into_iter()
            .filter(|(expression, _)| matches!(expression.as_str(), "helper" | "read"))
            .count()
    };
    let near = index(&files(), NO_SYSROOT);
    assert_eq!(into_dependency(&near), 2);
    assert_eq!(into_dependency(&facts), 0);
}

/// `gen` is a keyword in Rust 2024 and a plain name in Rust 2021. A call in a 2021 crate is read
/// with the edition of its crate, so it keeps its navigation link.
#[test]
fn a_call_is_read_with_the_edition_of_its_crate() {
    let facts = index(
        &[
            (
                "crates/Cargo.toml",
                "[package]\nname = \"old\"\nedition = \"2021\"\n",
            ),
            (
                "crates/src/lib.rs",
                "fn gen() {}\npub fn demo() {\n    gen();\n}\n",
            ),
        ],
        Some(RustAnalyzer {
            library: None,
            worker: None,
        }),
    );
    assert_eq!(names(&facts), [("gen".to_owned(), "ns.old.gen".to_owned())]);
}

/// Two members with one package name stay two crates: the link goes into the member that the
/// manifest path selects, not into the one that a name lookup finds first.
#[test]
fn a_dependency_links_into_the_member_that_its_path_selects() {
    let mut tree = files();
    tree.retain(|(path, _)| *path != "crates/Cargo.toml");
    tree.extend([
        (
            "crates/Cargo.toml",
            "[workspace]\nmembers = [\"base\", \"app\", \"two\"]\n",
        ),
        ("crates/two/Cargo.toml", BASE),
        ("crates/two/src/lib.rs", "pub fn second() {}\n"),
    ]);
    let linked = |facts: &Collected| names(facts).iter().any(|(call, _)| call == "helper");
    assert!(linked(&index(&tree, NO_SYSROOT)));

    let ambiguous = format!(
        "{APP}[dev-dependencies]\nbase = {{ package = \"base-crate\", path = \"../two\" }}\n"
    );
    tree.retain(|(path, _)| *path != "crates/app/Cargo.toml");
    tree.push(("crates/app/Cargo.toml", &ambiguous));
    let facts = index(&tree, NO_SYSROOT);
    assert!(!linked(&facts));
    assert!(facts
        .navigation_limitations
        .iter()
        .any(|why| why.contains("conflicting destinations: base")));
}
