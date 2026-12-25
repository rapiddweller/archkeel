// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The default-host compiler index keeps real test and macro call positions.

use std::path::Path;

use archkeel_facts::envelope::{Dirty, Facts};
use archkeel_facts::protocol::Version;
use archkeel_facts::request::{RustRequest, RustSettings, Scope, SourceInput};
use archkeel_facts::type_reach::CompilerReceipts;
use archkeel_facts::{CommonData, IntoSection, SymbolFact};

use crate::cargo_metadata::CargoMetadata;
use crate::rustc_facts::produce_for_scan;
use crate::rustc_facts::tests::scratch;
use crate::rustc_facts_cache::receipt_dir;

use super::{real_tools, REAL};

fn write(root: &Path, path: &str, content: &str) {
    let file = root.join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, content).unwrap();
}

fn code(root: &Path, receipts: Option<&CompilerReceipts>, metadata: &mut CargoMetadata) -> Facts {
    let roots = vec!["src".to_owned()];
    let (members, _) =
        crate::rustc_facts_members::for_scan(root, &roots, true, false, metadata).unwrap();
    let repo_root = crate::repository::Root::of(root.to_str().unwrap()).unwrap();
    let cargo_metadata = metadata.snapshot_for_roots(&repo_root, &roots, &[]);
    let request = RustRequest {
        protocol_version: Version::V17,
        source: SourceInput {
            root: root.to_str().unwrap().to_owned(),
            git_head: "a".repeat(40),
            dirty: Dirty::Known(false),
        },
        scope: Scope {
            roots,
            namespace: "fixture".to_owned(),
            exclude_test_sources: Some(false),
        },
        resolver: RustSettings {
            code_index: true,
            analyzer: None,
            cargo_metadata,
        },
    };
    let (reply, navigation) = archkeel_rust_collector::typed_reply(
        &request,
        archkeel_rust_collector::provenance(),
        Version::V17,
        receipts.map(Ok),
        Some(Ok(members)),
        &[],
    )
    .unwrap();
    assert_eq!(navigation, None);
    reply.facts
}

fn write_fixture(dir: &Path) {
    write(
        dir,
        "Cargo.toml",
        "[package]\nname = \"toy\"\nversion = \"0.0.0\"\nedition = \"2021\"\n",
    );
    write(
        dir,
        "Cargo.lock",
        "version = 4\n\n[[package]]\nname = \"toy\"\nversion = \"0.0.0\"\n",
    );
    write(
        dir,
        "build.rs",
        "fn main() { println!(\"cargo:rustc-cfg=compiler_probe\"); }\n",
    );
    write(
        dir,
        "src/lib.rs",
        concat!(
            "macro_rules! step { ($e:expr) => {{ $e }}; }\n",
            "pub struct Reader;\n",
            "impl Reader {\n",
            "    pub fn read(&self) {\n",
            "        step!(self.item());\n",
            "        step!(self.item());\n",
            "    }\n",
            "    fn item(&self) {}\n",
            "}\n",
            "macro_rules! make_fn { ($name:ident) => { pub fn $name() { Reader.read(); } }; }\n",
            "make_fn!(generated);\n",
            "pub fn first() {}\n",
            "pub fn second() {}\n",
            "macro_rules! both { () => {{ first(); second(); }}; }\n",
            "pub fn pair() { both!(); }\n",
        ),
    );
    write(
        dir,
        "tests/integration.rs",
        concat!(
            "use toy::Reader;\n",
            "fn helper() { Reader.read(); }\n",
            "#[test]\n",
            "fn checks_reader() { helper(); }\n",
            "fn pointer(p: fn()) { p(); }\n",
        ),
    );
}

#[test]
#[ignore = "needs the pinned toolchain with rustc-dev; run make rustc-facts-e2e"]
fn production_receipts_do_not_build_test_targets() {
    let _one = REAL.lock().unwrap_or_else(|e| e.into_inner());
    let tools = real_tools();
    let dir = scratch("production-targets");
    let cache = scratch("production-targets-cache");
    write_fixture(&dir);
    let manifest = dir.join("Cargo.toml");
    let base = std::fs::read_to_string(&manifest).unwrap();
    let scoped = format!("{base}\n[package.metadata.archkeel]\ntest-features = [\"fixture\"]\n[features]\nfixture = []\ntest_named_product = []\n");
    write(&dir, "Cargo.toml", &scoped);
    write(
        &dir,
        "src/lib.rs",
        "#[cfg(feature = \"fixture\")] compile_error!(\"test feature\");\npub fn run() {}\n",
    );
    write(&dir, "build.rs", "fn main() {}\n");
    write(
        &dir,
        "tests/integration.rs",
        "compile_error!(\"test only\");",
    );
    let mut metadata = CargoMetadata::new();
    let (receipts, failure) = produce_for_scan(
        &tools,
        &dir,
        &dir.join("Cargo.toml"),
        &cache,
        &receipt_dir(&cache).unwrap(),
        (Some(true), false),
        &mut metadata,
    )
    .map_err(|why| why.describe())
    .unwrap();
    assert_eq!(failure.map(|why| why.describe()), None);
    assert_eq!(receipts.runs.len(), 4);
    assert_eq!(
        receipts.runs[3].config.cfg_name(),
        "feature:toy/test_named_product"
    );
    assert_eq!(receipts.analysis.runs.len(), 4);
    assert!(receipts.analysis.runs.iter().all(|run| run.complete));
    for run in receipts.runs {
        assert!(!run.units.is_empty());
        assert!(run.units.iter().all(|unit| !unit.ends_with("-test")));
    }
    // A successful build still contradicts the declaration when Cargo activates the test feature.
    write(&dir, "src/lib.rs", "pub fn run() {}\n");
    write(
        &dir,
        "Cargo.toml",
        &format!("{scoped}default = [\"fixture\"]\n"),
    );
    let mut metadata = CargoMetadata::new();
    let (receipts, failure) = produce_for_scan(
        &tools,
        &dir,
        &manifest,
        &cache,
        &receipt_dir(&cache).unwrap(),
        (Some(true), false),
        &mut metadata,
    )
    .map_err(|why| why.describe())
    .unwrap();
    assert!(failure.is_some());
    assert!(receipts.runs.is_empty());
    assert!(receipts.analysis.runs.iter().any(|run| !run.complete));
}

#[test]
#[ignore = "needs the pinned toolchain with rustc-dev; run make rustc-facts-e2e"]
fn rust_code_index_keeps_test_and_macro_call_sites() {
    let _one = REAL.lock().unwrap_or_else(|e| e.into_inner());
    let tools = real_tools();
    let dir = scratch("call-index-workspace");
    let cache = scratch("call-index-cache");
    let manifest = dir.join("Cargo.toml");
    write_fixture(&dir);
    let published = receipt_dir(&cache).unwrap();
    let mut metadata = CargoMetadata::new();
    let (receipts, failure) = produce_for_scan(
        &tools,
        &dir,
        &manifest,
        &cache,
        &published,
        (Some(false), true),
        &mut metadata,
    )
    .map_err(|why| why.describe())
    .unwrap();
    assert_eq!(failure.map(|why| why.describe()), None);
    assert_eq!(receipts.runs.len(), 1);
    let facts = code(&dir, Some(&receipts), &mut metadata);
    let symbols: std::collections::BTreeMap<_, _> = facts
        .sections
        .iter()
        .filter_map(SymbolFact::records)
        .flatten()
        .filter_map(|row| match row.payload() {
            SymbolFact::Function(c) | SymbolFact::Method(c) => Some((row.fact_id(), c)),
            _ => None,
        })
        .collect();
    let calls = facts
        .sections
        .iter()
        .filter_map(archkeel_facts::CallFact::records)
        .flatten();
    let mut found = Vec::new();
    for row in calls {
        let data = row.payload().data();
        let Some(target) = &data.compiler_target else {
            continue;
        };
        let source = match &data.source_definition_id {
            archkeel_facts::nullable::Nullable::Value(source) => Some(source),
            _ => None,
        }
        .expect("compiler call source");
        let evidence = &row.evidence_ids[0];
        let place = facts
            .evidence
            .iter()
            .find(|item| &item.id == evidence)
            .unwrap();
        found.push((
            symbols[source].name.as_str(),
            symbols[target].name.as_str(),
            place.file.as_str(),
            place.line,
        ));
    }
    found.sort_unstable();
    assert_eq!(
        found,
        [
            ("checks_reader", "helper", "tests/integration.rs", 4),
            ("helper", "read", "tests/integration.rs", 2),
            ("read", "item", "src/lib.rs", 5),
            ("read", "item", "src/lib.rs", 6),
        ]
    );
    assert!(symbols
        .values()
        .any(|entry| entry.name == "checks_reader" && entry.is_test == Some(true)));

    assert_conflicting_pair(&facts);

    let no_compiler = code(&dir, None, &mut metadata);
    assert_written_link_without_a_compiler(&no_compiler);
    assert!(!no_compiler
        .sections
        .iter()
        .filter_map(archkeel_facts::CallFact::records)
        .flatten()
        .any(|row| row.payload().data().compiler_target.is_some()));
    write(&dir, "tests/integration.rs", "fn different() {}\n");
    let stale = code(&dir, Some(&receipts), &mut metadata);
    assert!(!stale
        .sections
        .iter()
        .filter_map(archkeel_facts::CallFact::records)
        .flatten()
        .any(|row| row.payload().data().compiler_target.is_some()));
}

#[test]
fn a_code_index_without_a_compiler_keeps_the_written_link() {
    let dir = scratch("call-index-no-compiler");
    write_fixture(&dir);
    assert_written_link_without_a_compiler(&code(&dir, None, &mut CargoMetadata::new()));
}

/// The written path proves one call without a compiler. Each other call names the missing fact.
fn assert_written_link_without_a_compiler(facts: &Facts) {
    let (written, open): (Vec<_>, Vec<_>) = facts
        .sections
        .iter()
        .filter_map(archkeel_facts::CallFact::records)
        .flatten()
        .map(|row| row.payload().data())
        .partition(|data| data.written_target.is_some());
    let names: Vec<_> = written
        .iter()
        .map(|data| data.expression.as_str())
        .collect();
    assert_eq!(names, ["helper"]);
    assert!(!open.is_empty());
    assert!(open
        .iter()
        .all(|data| data.reason.as_deref() == Some("no compiler call evidence")));
}

/// One invocation that expands to two calls keeps both candidates and binds neither.
fn assert_conflicting_pair(facts: &Facts) {
    let pair: Vec<_> = facts
        .sections
        .iter()
        .filter_map(archkeel_facts::CallFact::records)
        .flatten()
        .map(|row| row.payload().data())
        .filter(|data| data.source_scope.ends_with("pair"))
        .collect();
    assert_eq!(pair.len(), 1, "{pair:?}");
    assert_eq!(
        pair[0].status,
        archkeel_facts::vocab::Status::PartiallyResolved
    );
    assert_eq!(pair[0].compiler_target, None);
    assert_eq!(pair[0].candidate_count, 2);
    assert_eq!(
        pair[0].reason.as_deref(),
        Some("conflicting compiler call targets")
    );
    let mut targets = pair[0].targets.clone();
    targets.sort_unstable();
    assert_eq!(targets, ["fixture.toy.first", "fixture.toy.second"]);
}
