// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: Explorer follows callers in a code index without rust-analyzer (#3086).

use std::collections::BTreeSet;

use archkeel_facts::envelope::{Dirty, Profile, Provenance};
use archkeel_facts::protocol::Version;
use archkeel_facts::request::{RustRequest, RustSettings, Scope, SourceInput};
use archkeel_facts::vocab::Status;
use archkeel_facts::CommonData;
use archkeel_source::test_tree::Tree;

use crate::collect::collect_with;
use crate::reply::Collected;

const SOURCE: &str = "mod other;
use other::helper;
pub fn direct() { helper(); crate::other::helper(); other::helper(); }
pub struct Local;
impl Local {
    pub fn outer(&self) { self.inner(); }
    fn inner(&self) {}
}
#[cfg(unix)]
fn platform() {}
#[cfg(not(unix))]
fn platform() {}
pub fn open(helper: fn(), local: &Local) {
    helper();
    platform();
    local.outer();
    let _ = || crate::other::helper();
}
#[cfg(test)]
mod tests {
    #[test]
    fn case() { super::direct(); }
}
";

fn scan(source: &str, code_index: bool) -> Collected {
    let files = [
        (
            "crates/Cargo.toml",
            "[package]\nname = \"app\"\nedition = \"2021\"\n",
        ),
        ("crates/src/lib.rs", source),
        ("crates/src/other.rs", "pub fn helper() {}\n"),
        ("crates/src/imp.rs", "pub fn helper() {}\n"),
        ("crates/src/mock.rs", "pub fn helper() {}\n"),
        (
            "crates/src/double.rs",
            "#![cfg(test)]\npub fn helper() {}\n",
        ),
    ];
    let root = Tree::new(&files);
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
            exclude_test_sources: Some(!code_index),
        },
        resolver: RustSettings {
            code_index,
            analyzer: None,
            cargo_metadata: crate::test_cargo::state_for(&root.path(), &["crates".to_owned()]),
        },
    };
    let provenance = Provenance::native(Profile::Rust, ("1", "d"), ("1.88.0", "1.88"));
    collect_with(&request, provenance, None, |_, _| None)
}

/// Written expression and proven target of each linked call, with its record identity.
fn links(source: &str, code_index: bool) -> BTreeSet<(String, i64, String)> {
    let facts = scan(source, code_index);
    facts
        .calls
        .iter()
        .filter_map(|row| {
            let data = row.payload().data();
            let target = data.written_target.as_ref()?;
            assert_eq!(data.targets.len(), 1);
            let line = facts
                .evidence
                .iter()
                .find(|site| site.id == row.evidence_ids[0])?
                .line;
            let id = format!(
                "{} {}",
                row.fact_id().as_str(),
                target.definition_id.as_str()
            );
            Some((data.targets[0].clone(), line, id))
        })
        .collect()
}

fn short(found: &BTreeSet<(String, i64, String)>) -> Vec<(String, i64)> {
    found
        .iter()
        .map(|(name, line, _)| (name.clone(), *line))
        .collect()
}

#[test]
fn a_code_index_without_navigation_keeps_each_link_of_the_base_scan() {
    let (base, code) = (links(SOURCE, false), links(SOURCE, true));
    let proven = [
        ("ns.app.Local.inner", 6),
        ("ns.app.other.helper", 3),
        ("ns.app.other.helper", 3),
    ]
    .map(|(name, line)| (name.to_owned(), line));
    // The call through the imported name `helper` has no witness in a Base scan either.
    assert_eq!(short(&base), proven);
    assert!(base.is_subset(&code), "{base:#?}\n{code:#?}");
    // Only the test code adds a link. The shadowed name, the two `cfg` definitions, the method
    // of another receiver and the deferred call in the closure stay open.
    let added: BTreeSet<_> = code.difference(&base).cloned().collect();
    assert_eq!(short(&added), [("ns.app.direct".to_owned(), 22)]);
}

/// The Base scan does not read the parameter that only the test build has. The Code scan reads it,
/// so its open call is the better answer and the Base link must go.
#[test]
fn a_test_only_parameter_that_hides_the_function_opens_the_call() {
    let source = "mod other;
fn publish() {}
pub fn lock(#[cfg(test)] publish: fn()) { publish(); }
";
    assert_eq!(
        short(&links(source, false)),
        [("ns.app.publish".to_owned(), 3)]
    );
    assert!(links(source, true).is_empty());
}

#[test]
fn a_call_in_a_macro_argument_stays_open_in_both_scans() {
    let source = "mod other;
fn value() -> u8 { 1 }
pub fn show() { println!(\"{}\", value()); }
";
    assert!(links(source, false).is_empty());
    assert!(links(source, true).is_empty());
}

/// Both edits keep the position, and so the identity of the call. The link follows the text.
#[test]
fn an_edited_callee_at_the_same_position_gets_the_new_target() {
    let source = |callee: &str| {
        format!("mod other;\nfn a() {{}}\nfn b() {{}}\npub fn run() {{ {callee}(); }}\n")
    };
    for code_index in [false, true] {
        let before = links(&source("a"), code_index);
        let after = links(&source("b"), code_index);
        assert_eq!(short(&before), [("ns.app.a".to_owned(), 4)]);
        assert_eq!(short(&after), [("ns.app.b".to_owned(), 4)]);
        let call = |found: &BTreeSet<(String, i64, String)>| {
            let (_, _, id) = found.first().unwrap();
            id.split(' ').next().unwrap().to_owned()
        };
        assert_eq!(call(&before), call(&after));
    }
}

/// In a production build each `run` calls another function than the one that only the test build
/// has, or the file decides it by a feature.
const ALTERNATIVES: [(&str, &str); 10] = [
    (
        "a conditional import",
        "mod other;
#[cfg(not(test))]
use other::helper;
#[cfg(test)]
fn helper() {}
pub fn run() { helper(); }
",
    ),
    (
        "a glob import that the test function hides",
        "mod other;
use other::*;
#[cfg(test)]
fn helper() {}
pub fn run() { helper(); }
",
    ),
    (
        "a test file before its alternative",
        "#[cfg(test)]
#[path = \"mock.rs\"]
mod imp;
#[cfg(not(test))]
#[path = \"other.rs\"]
mod imp;
pub fn run() { crate::imp::helper(); }
",
    ),
    (
        "a test file after its alternative",
        "#[cfg(not(test))]
#[path = \"other.rs\"]
mod imp;
#[cfg(test)]
#[path = \"mock.rs\"]
mod imp;
pub fn run() { crate::imp::helper(); }
",
    ),
    (
        "an inline test module",
        "mod other;
#[cfg(test)]
mod imp { pub fn helper() {} }
#[cfg(not(test))]
use other as imp;
pub fn run() { crate::imp::helper(); }
",
    ),
    (
        "a file in an inline test module",
        "mod other;
#[cfg(test)]
mod outer { #[path = \"../mock.rs\"] pub mod imp; }
#[cfg(not(test))]
mod outer { pub use crate::other as imp; }
pub fn run() { crate::outer::imp::helper(); }
",
    ),
    (
        "a file that removes itself",
        "mod other;
mod double;
#[cfg(not(test))]
use other as double;
pub fn run() { crate::double::helper(); }
",
    ),
    (
        "a feature import",
        "mod other;
#[cfg(feature = \"fast\")]
use other::helper;
#[cfg(not(feature = \"fast\"))]
fn helper() {}
pub fn run() { helper(); }
",
    ),
    (
        "a feature file",
        "#[cfg(feature = \"fast\")]
#[path = \"mock.rs\"]
mod imp;
#[cfg(not(feature = \"fast\"))]
#[path = \"other.rs\"]
mod imp;
pub fn run() { crate::imp::helper(); }
",
    ),
    (
        "a conditional path attribute",
        "#[cfg_attr(test, path = \"mock.rs\")]
mod imp;
pub fn run() { crate::imp::helper(); }
",
    ),
];

#[test]
fn a_production_call_never_names_a_function_that_one_build_replaces() {
    let mut wrong = Vec::new();
    for (case, source) in ALTERNATIVES {
        for code_index in [false, true] {
            let found = links(source, code_index);
            if !found.is_empty() {
                wrong.push((case, code_index, short(&found)));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Test code runs in the test build only, so there the test function is the right target.
#[test]
fn test_code_links_to_the_function_of_the_test_build() {
    let source = "mod other;
#[cfg(not(test))]
use other::helper;
#[cfg(test)]
fn helper() {}
pub fn run() { helper(); }
#[cfg(test)]
fn probe() { helper(); }
#[cfg(test)]
mod tests {
    #[test]
    fn case() { super::helper(); super::run(); }
}
";
    assert!(links(source, false).is_empty());
    assert_eq!(
        short(&links(source, true)),
        [
            ("ns.app.helper".to_owned(), 8),
            ("ns.app.helper".to_owned(), 12),
            ("ns.app.run".to_owned(), 12),
        ]
    );
}

/// An imported name has no witness. The row must not say `resolved` without a target.
#[test]
fn a_call_without_a_witness_stays_open_with_a_reason_in_a_code_index() {
    let source = "mod other;
use crate::other::helper;
pub fn run() { helper(); }
";
    let facts = scan(source, true);
    assert_eq!(facts.calls.len(), 1);
    let data = facts.calls[0].payload().data();
    assert!(data.written_target.is_none());
    assert_eq!(data.status, Status::Unresolved);
    assert!(data.targets.is_empty());
    assert_eq!(data.reason.as_deref(), Some("no compiler call evidence"));
}

#[test]
fn a_call_to_a_test_function_names_the_reason_in_a_code_index() {
    let facts = scan(ALTERNATIVES[0].1, true);
    assert_eq!(facts.calls.len(), 1);
    assert_eq!(
        facts.calls[0].payload().data().reason.as_deref(),
        Some("Only the test build has the function that the path names")
    );
}
