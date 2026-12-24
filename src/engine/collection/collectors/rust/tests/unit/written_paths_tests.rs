// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: Explorer follows callers in a code index without rust-analyzer (#3086).

use std::collections::BTreeSet;

use archkeel_facts::envelope::{Dirty, Profile, Provenance};
use archkeel_facts::protocol::Version;
use archkeel_facts::request::{RustRequest, RustSettings, Scope, SourceInput};
use archkeel_facts::CommonData;
use archkeel_source::test_tree::Tree;

use crate::collect::collect_with;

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

/// Written expression and proven target of each linked call, with its record identity.
fn links(source: &str, code_index: bool) -> BTreeSet<(String, i64, String)> {
    let files = [
        (
            "crates/Cargo.toml",
            "[package]\nname = \"app\"\nedition = \"2021\"\n",
        ),
        ("crates/src/lib.rs", source),
        ("crates/src/other.rs", "pub fn helper() {}\n"),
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
    let facts = collect_with(&request, provenance, None, |_, _| None);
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
    let added: Vec<_> = code.difference(&base).collect();
    assert!(
        added
            .iter()
            .all(|(name, line, _)| name == "ns.app.direct" && *line == 22),
        "{added:#?}"
    );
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
