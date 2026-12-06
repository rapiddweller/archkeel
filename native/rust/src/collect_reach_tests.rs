// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// The platform premise requires written bindings that join to selected files.

use crate::collect::tests::{APP, BASE, WORKSPACE};
use archkeel_facts::envelope::{Dirty, Profile, Provenance};
use archkeel_facts::request::{RustRequest, RustSettings, Scope, Snapshot};
use archkeel_facts::type_reach::{FactsRefusal, RefusalCause};
use archkeel_snapshot::test_tree::Tree;
use archkeel_wire::protocol::Version;

fn reach(module: &str, file: &str, record: &str) -> crate::type_reach::Announced {
    let mut facts = crate::type_reach_facts::Facts::default();
    let text = format!(
        "{{\"k\":\"build\",\"test\":false}}\n{{\"k\":\"str\",\"v\":[\"{module}\",\"{file}\"]}}\n{record}"
    );
    facts.absorb(&text).unwrap();
    let mut linked = crate::type_reach_facts::Facts::default();
    linked.absorb(&text).unwrap();
    facts.analysis_written = Some(linked.written);
    facts.analysis_matrix_complete = true;
    Some(Ok((vec![facts], "aarch64-apple-darwin".to_owned())))
}

const BINDING: &str = r#"{"k":"door_bindings","m":0,"file":1,"key":0,"bindings":[]}"#;
const APP_FILE: &str = "crates/app/src/lib.rs";

#[test]
fn saved_reply_reads_the_written_site_extension() {
    let reply = typed(reach("app", APP_FILE, BINDING));
    let mut archive = serde_json::to_value(&reply).unwrap();
    archive["protocol_version"] = serde_json::json!("14.0.0");
    archive["facts"]["written_sites"] =
        serde_json::to_value(reply.facts.written_sites.unwrap()).unwrap();
    let saved: archkeel_facts::envelope::Reply = serde_json::from_value(archive).unwrap();
    assert!(saved.facts.written_sites.unwrap().complete);
}

fn typed(announce: crate::type_reach::Announced) -> archkeel_facts::envelope::Reply {
    let tree = Tree::new(&[
        ("crates/Cargo.toml", WORKSPACE),
        ("crates/base/Cargo.toml", BASE),
        ("crates/base/src/lib.rs", "pub fn f() {}"),
        ("crates/app/Cargo.toml", APP),
        ("crates/app/src/lib.rs", "pub fn g() {}"),
    ]);
    let request = RustRequest {
        protocol_version: Version::V8,
        snapshot: Snapshot {
            root: tree.path(),
            git_head: "a".repeat(40),
            dirty: Dirty::Known(false),
        },
        scope: Scope {
            roots: vec!["crates".to_owned()],
            namespace: "ns".to_owned(),
            exclude_test_sources: Some(false),
        },
        resolver: RustSettings {},
    };
    let provenance = Provenance::native(Profile::Rust, ("1", "d"), ("1.88.0", "1.88"));
    crate::collect::collect_with(&request, provenance, None, |_, _| announce)
        .typed(Version::V8)
        .unwrap()
}

#[test]
fn a_reply_with_bound_written_facts_names_the_host() {
    let reply = typed(reach("app", APP_FILE, BINDING));
    assert!(reply.facts.written_sites.unwrap().complete);
    assert!(reply
        .facts
        .scope_premise
        .unwrap()
        .contains("host target aarch64-apple-darwin"));
}

#[test]
fn saved_written_sites_keep_the_compiler_inventory_and_refuse_corruption() {
    let records = concat!(
        r#"{"k":"door_bindings","m":0,"file":1,"key":0,"bindings":[]}"#,
        "\n",
        r#"{"k":"door_site","from":0,"file":1,"line":1,"col":0,"end_line":1,"site":null,"cause":"generic_or_virtual"}"#
    );
    let live = typed(reach("app", APP_FILE, records));
    let written = live.facts.written_sites.as_ref().unwrap();
    assert!(written.complete);
    assert!(written
        .configurations
        .iter()
        .any(|config| !config.sites.is_empty()));
    let mut archive = serde_json::to_value(&live).unwrap();
    archive["protocol_version"] = serde_json::json!("14.0.0");
    archive["facts"]["written_sites"] = serde_json::to_value(written).unwrap();
    let saved: archkeel_facts::envelope::Reply = serde_json::from_value(archive.clone()).unwrap();
    assert_eq!(saved.facts.written_sites.as_ref(), Some(written));

    archive["facts"]
        .as_object_mut()
        .unwrap()
        .remove("written_sites");
    let old: archkeel_facts::envelope::Reply = serde_json::from_value(archive.clone()).unwrap();
    assert!(old.facts.written_sites.is_none());

    archive["facts"]["written_sites"] = serde_json::json!({
        "complete": true,
        "configurations": [{"name": "default", "bindings": [], "sites": [{"source": 42}]}]
    });
    assert!(serde_json::from_value::<archkeel_facts::envelope::Reply>(archive).is_err());
}

#[test]
fn old_reply_has_no_written_coverage_and_corrupt_inventory_is_refused() {
    let live = typed(reach("app", APP_FILE, BINDING));
    let mut old = serde_json::to_value(&live).unwrap();
    let facts = old["facts"].as_object_mut().unwrap();
    facts.remove("written_sites");
    let read: archkeel_facts::envelope::Reply = serde_json::from_value(old.clone()).unwrap();
    assert!(read.facts.written_sites.is_none());
    old["facts"]["written_sites"] = serde_json::json!({
        "complete": true,
        "configurations": [{"name": "default", "bindings": [], "sites": [{"source": 42}]}]
    });
    assert!(serde_json::from_value::<archkeel_facts::envelope::Reply>(old).is_err());
}

#[test]
fn bound_written_facts_do_not_complete_an_unavailable_release_matrix() {
    let (mut facts, host) = reach("app", APP_FILE, BINDING).unwrap().unwrap();
    facts[0].analysis_matrix_complete = false;
    let written = typed(Some(Ok((facts, host)))).facts.written_sites.unwrap();
    assert!(!written.complete);
    assert_eq!(written.configurations.len(), 2);
}

#[test]
fn a_reply_without_facts_names_no_host() {
    assert!(!typed(None)
        .facts
        .scope_premise
        .unwrap()
        .contains("host target"));
}

#[test]
fn unavailable_facts_name_no_host() {
    let failed = typed(Some(Err(FactsRefusal::new(
        RefusalCause::CargoCheckFailed,
        "cargo check failed",
    ))));
    assert!(!failed.facts.scope_premise.unwrap().contains("host target"));
}

#[test]
fn legacy_names_and_unmatched_bindings_do_not_prove_coverage() {
    let legacy = r#"{"k":"mod","m":0}"#;
    for facts in [
        reach("app", APP_FILE, legacy),
        reach("other", APP_FILE, BINDING),
        reach("app", "elsewhere/src/lib.rs", BINDING),
    ] {
        let reply = typed(facts);
        assert!(!reply.facts.scope_premise.unwrap().contains("host target"));
        assert!(!reply.facts.written_sites.unwrap().complete);
    }
}

#[test]
fn rewording_a_compiler_refusal_leaves_every_gap_id_unchanged() {
    let denied = |text: &str| {
        Some(Err(FactsRefusal::new(
            RefusalCause::OperatorNotAllowed,
            text,
        )))
    };
    let first = typed(denied("the operator did not allow type reach"));
    let second = typed(denied("the operator has not enabled compiler facts"));
    let ids = |reply: &archkeel_facts::envelope::Reply| {
        reply
            .facts
            .coverage
            .gaps
            .iter()
            .map(|gap| gap.id.as_str().to_owned())
            .collect::<std::collections::BTreeSet<_>>()
    };
    assert_ne!(first.facts.coverage.gaps, second.facts.coverage.gaps);
    assert_eq!(ids(&first), ids(&second));
}
