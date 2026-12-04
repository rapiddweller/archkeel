// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// AD-406, issue #1095 slice 2: one producer, two validated doors.

use std::fs;
use std::path::Path;

use super::*;
use crate::tests::{commit, copy, identity, scan};
use archkeel_facts::envelope::{CollectionState, LimitSupport};
use serde_json::Value;

#[test]
fn rust_witnesses_reject_wrong_targets_and_leave_dispatch_open() {
    use archkeel_facts::vocab::Status;
    use archkeel_facts::{CallFact, Section, SymbolFact};

    let root = repository();
    fs::write(
        root.join("src/lib.rs"),
        r#"
        fn first() {}
        fn second() {}
        fn run(f: fn()) { first(); f(); }
        struct A;
        struct B;
        impl A {
            fn start(&self) { self.finish(); }
            fn finish(&self) {}
            fn open(&self, other: &A) { other.finish(); }
        }
        impl B { fn finish(&self) {} }
    "#,
    )
    .unwrap();
    let scanned = scan(&identity(root.to_str().unwrap()), 1 << 26).unwrap();
    let reply = scanned.reply.reply().clone();
    let symbols = reply
        .facts
        .sections
        .iter()
        .find_map(|section| match section {
            Section::Symbols(rows) => Some(rows),
            _ => None,
        })
        .unwrap();
    let find = |suffix: &str| {
        symbols
            .iter()
            .find(|row| match &row.data {
                SymbolFact::Function(data) | SymbolFact::Method(data) => {
                    data.qualified_name.ends_with(suffix)
                }
                _ => false,
            })
            .unwrap()
            .id
            .clone()
    };
    let first = find(".first");
    let second = find(".second");
    let a_finish = find(".A.finish");
    let b_finish = find(".B.finish");
    assert!(crate::run::check(&reply.facts).is_ok());
    let witnesses = reply.facts.direct_calls.as_ref().unwrap();
    assert!(witnesses.iter().any(|link| link.1 == first));
    assert!(witnesses.iter().any(|link| link.1 == a_finish));
    for (from, to) in [(first, second), (a_finish.clone(), b_finish.clone())] {
        let mut forged = reply.clone();
        let link = forged
            .facts
            .direct_calls
            .as_mut()
            .unwrap()
            .iter_mut()
            .find(|link| link.1 == from)
            .unwrap();
        link.1 = to;
        assert!(crate::run::check(&forged.facts).is_err());
    }
    let other_method = symbols.iter().find(|row| row.id == b_finish).unwrap();
    rejects_method_with_another_owner(reply.facts.clone(), &a_finish, other_method);
    let calls = reply
        .facts
        .sections
        .iter()
        .find_map(|section| match section {
            Section::Calls(rows) => Some(rows),
            _ => None,
        })
        .unwrap();
    for expression in ["f", "finish"] {
        let open = calls
            .iter()
            .find(|row| {
                matches!(&row.data, CallFact::Calls(data)
            if data.expression == expression && data.status == Status::Unresolved
                && data.targets.is_empty() && data.target_evidence_ids.is_none())
            })
            .unwrap();
        assert!(!witnesses.iter().any(|link| link.0 == open.id));
    }
}

fn rejects_method_with_another_owner(
    mut forged: archkeel_facts::envelope::Facts,
    original: &archkeel_facts::ids::FactId,
    other: &archkeel_facts::Record<archkeel_facts::SymbolFact>,
) {
    use archkeel_facts::{CallFact, Section, SymbolFact};

    let other_data = match &other.data {
        SymbolFact::Method(data) => Some(data),
        _ => None,
    }
    .expect("expected B.finish");
    let link = forged
        .direct_calls
        .as_mut()
        .unwrap()
        .iter_mut()
        .find(|link| &link.1 == original)
        .unwrap();
    link.1 = other.id.clone();
    let call = forged
        .sections
        .iter_mut()
        .filter_map(|section| match section {
            Section::Calls(rows) => Some(rows),
            _ => None,
        })
        .flatten()
        .find_map(|row| match &mut row.data {
            CallFact::Calls(data) if row.id == link.0 => Some(data),
            _ => None,
        })
        .unwrap();
    call.targets = vec![other_data.qualified_name.clone()];
    call.target_evidence_ids = Some(other.evidence_ids.clone());
    assert!(crate::run::check(&forged).is_err());
}

pub(super) fn repository() -> crate::repository::tests::Scratch {
    let root = crate::repository::tests::scratch("rust");
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"example\"\nversion = \"0.0.0\"\n",
    )
    .unwrap();
    fs::write(root.join("src/lib.rs"), "pub fn example() {}\n").unwrap();
    fs::write(root.join("archkeel.toml"), "[scan]\nlanguage = \"rust\"\nroots = [\".\"]\nnamespace = \"app\"\ncontract = \"contract.json\"\n").unwrap();
    fs::write(root.join("contract.json"), "{}").unwrap();
    commit(&root);
    root
}

pub(super) fn public_reply(request: &[u8]) -> archkeel_store::Ingested {
    let request: Request = serde_json::from_slice(request).unwrap();
    request.validate().unwrap();
    let request = request.rust().unwrap();
    let bytes = run::isolated(move || {
        archkeel_rust_collector::encoded_reply(
            &request,
            archkeel_rust_collector::provenance(),
            archkeel_facts::protocol::reply_version(request.protocol_version),
        )
    })
    .unwrap()
    .unwrap();
    archkeel_store::ingest_reply(&bytes, 1 << 30).unwrap()
}

fn equal(request: &[u8]) {
    let binary = public_reply(request);
    let linked = run::collect(Profile::Rust, request).unwrap();
    // Linked-only route and scope states have no archive witness; all other facts remain equal.
    let mut stated = linked.reply().clone();
    let states = stated.facts.coverage.scope_states.take().unwrap();
    let expected = if binary.reply().facts.coverage.full_scope {
        CollectionState::Complete
    } else {
        CollectionState::Partial
    };
    assert_eq!(states.source, expected);
    let limits = stated.facts.profile_limits.take().unwrap();
    assert_eq!(limits.interface_boundary, LimitSupport::Supported);
    assert_eq!(limits.dependency_symbols, LimitSupport::Supported);
    let features = &mut stated.facts.capabilities.resolution_features;
    assert_eq!(features.pop().as_deref(), Some("rust-item-routes-v2"));
    assert_eq!(
        serde_json::to_vec(&stated).unwrap(),
        serde_json::to_vec(binary.reply()).unwrap(),
        "both store doors must keep byte-equal canonical facts"
    );
}

#[test]
fn the_rust_fixtures_use_the_same_validated_facts_and_request() {
    for exclude in [false, true] {
        let root = repository();
        if exclude {
            let config = root.join("archkeel.toml");
            let text = fs::read_to_string(&config).unwrap();
            fs::write(config, format!("{text}exclude_test_sources = true\n")).unwrap();
        }
        let scanned = scan(&identity(root.to_str().unwrap()), 1 << 26).unwrap();
        assert_eq!(scanned.profile, Profile::Rust);
        assert!(matches!(scanned.request.resolver, Resolver::Rust(_)));
        equal(&serde_json::to_vec(&scanned.request).unwrap());
    }
}

#[test]
fn a_saved_rust_reply_keeps_its_written_inventory_without_live_authority() {
    let root = repository();
    let scanned = scan(&identity(root.to_str().unwrap()), 1 << 26).unwrap();
    let live = &scanned.reply;
    assert!(live.linked());
    let written = live.reply().facts.written_sites.as_ref().unwrap();
    assert!(!written.complete);

    let bytes = archkeel_store::save_reply(live).unwrap();
    let saved = archkeel_store::ingest_reply(&bytes, 1 << 26).unwrap();
    assert!(!saved.linked());
    assert_eq!(saved.reply().facts.written_sites.as_ref(), Some(written));
    assert_eq!(
        saved.reply().facts.scope_premise,
        live.reply().facts.scope_premise
    );
    assert_eq!(
        saved.reply().protocol_version,
        archkeel_facts::envelope::ProtocolVersion::V12
    );
}

#[test]
fn rust_archive_reads_legacy_and_rejects_a_damaged_inventory() {
    use std::io::Read;

    let root = repository();
    let scanned = scan(&identity(root.to_str().unwrap()), 1 << 26).unwrap();
    let live = &scanned.reply;
    let compressed = |value: &Value| {
        let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        serde_json::to_writer(&mut encoder, value).unwrap();
        encoder.finish().unwrap()
    };
    let legacy = serde_json::to_value(live.reply()).unwrap();
    let old = archkeel_store::ingest_reply(&compressed(&legacy), 1 << 26).unwrap();
    assert!(!old.linked());
    assert!(old.reply().facts.written_sites.is_none());

    let saved = archkeel_store::save_reply(live).unwrap();
    let mut json = String::new();
    flate2::read::ZlibDecoder::new(saved.as_slice())
        .read_to_string(&mut json)
        .unwrap();
    let mut damaged: Value = serde_json::from_str(&json).unwrap();
    let mut missing = damaged.clone();
    missing["facts"]
        .as_object_mut()
        .unwrap()
        .remove("written_sites");
    missing["facts"]
        .as_object_mut()
        .unwrap()
        .remove("scope_premise");
    let missing = archkeel_store::ingest_reply(&compressed(&missing), 1 << 26).unwrap();
    assert!(!missing.linked());
    assert!(missing.reply().facts.written_sites.is_none());
    assert!(missing.reply().facts.scope_premise.is_none());
    let mut bad_scope = damaged.clone();
    bad_scope["facts"]["scope_premise"] = serde_json::json!(42);
    assert!(archkeel_store::ingest_reply(&compressed(&bad_scope), 1 << 26).is_err());
    damaged["facts"]["written_sites"] = serde_json::json!({
        "complete": true,
        "configurations": [{"name": "default", "bindings": [], "sites": [{"source": 42}]}]
    });
    assert!(archkeel_store::ingest_reply(&compressed(&damaged), 1 << 26).is_err());
    damaged["protocol_version"] = serde_json::json!("11.0.0");
    damaged["facts"]["written_sites"] =
        serde_json::to_value(live.reply().facts.written_sites.as_ref().unwrap()).unwrap();
    assert!(archkeel_store::ingest_reply(&compressed(&damaged), 1 << 26).is_err());
    let mut old_extra = legacy;
    old_extra["facts"]["written_sites"] = Value::Null;
    assert!(archkeel_store::ingest_reply(&compressed(&old_extra), 1 << 26).is_err());
}

#[test]
fn written_sites_must_cite_existing_evidence_in_both_store_doors() {
    let root = repository();
    let scanned = scan(&identity(root.to_str().unwrap()), 1 << 26).unwrap();
    let mut reply = scanned.reply.reply().clone();
    let evidence = reply.facts.evidence.first().unwrap().id.as_str().to_owned();
    let site = archkeel_facts::door::Site {
        source: "app.example".to_owned(),
        target_kind: None,
        other_crate: false,
        evidence,
        identity: None,
        used: archkeel_facts::door::Use::Unresolved(
            archkeel_facts::door::UnresolvedCause::GenericOrVirtual,
        ),
    };
    reply.facts.written_sites = Some(archkeel_facts::door::WrittenSites {
        complete: false,
        configurations: vec![archkeel_facts::door::Configuration {
            sites: vec![site],
            ..Default::default()
        }],
        ..Default::default()
    });
    let valid = archkeel_store::ingest_typed(reply.clone()).unwrap();
    let saved = archkeel_store::ingest_reply(&archkeel_store::save_reply(&valid).unwrap(), 1 << 26)
        .unwrap();
    assert!(!saved.linked());
    assert!(!saved.reply().facts.written_sites.as_ref().unwrap().complete);
    assert_eq!(
        saved.reply().facts.written_sites,
        valid.reply().facts.written_sites
    );
    reply.facts.written_sites.as_mut().unwrap().configurations[0].sites[0].evidence =
        "EVD-not-present".to_owned();
    let archived = serde_json::to_value(archkeel_facts::envelope::SavedReply::new(&reply)).unwrap();
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    serde_json::to_writer(&mut encoder, &archived).unwrap();
    let expected = "dangling source evidence reference: EVD-not-present";
    assert_eq!(
        archkeel_store::ingest_reply(&encoder.finish().unwrap(), 1 << 26)
            .err()
            .as_deref(),
        Some(expected)
    );
    assert_eq!(
        archkeel_store::ingest_typed(reply).err().as_deref(),
        Some(expected)
    );
}

#[test]
fn the_native_workspace_collects_without_a_shell_reply() {
    let root = crate::repository::tests::scratch("native");
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    fs::create_dir_all(root.join("native")).unwrap();
    for entry in fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        if entry.file_name() == "target" {
            continue;
        }
        let target = root.join("native").join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
    commit(&root);
    let identity = Identity {
        config: "native/archkeel.toml",
        ..identity(root.to_str().unwrap())
    };
    let scanned = scan(&identity, 1 << 26).unwrap();
    assert_eq!(scanned.profile, Profile::Rust);
    // Missing compiler facts leave a typed inventory gap.
    let facts = &scanned.reply.reply().facts;
    assert!(facts.scope_premise.is_some());
    let written = facts.written_sites.as_ref().unwrap();
    assert!(!written.complete);
    assert!(written.unavailable.is_some());
    assert!(
        scanned.reply.reply().facts.files.len() > 200,
        "{} files",
        scanned.reply.reply().facts.files.len()
    );
    equal(&serde_json::to_vec(&scanned.request).unwrap());
}

#[test]
fn the_rust_corpus_uses_byte_equal_facts_through_both_store_doors() {
    // The Python corpus test keeps every materialized repository alive during this test.
    let Some(manifest) = std::env::var_os("ARCHKEEL_COLLECT_RUST_REQUESTS") else {
        return;
    };
    let cases: Vec<(String, Value)> = serde_json::from_slice(&fs::read(manifest).unwrap()).unwrap();
    assert!(!cases.is_empty());
    for (name, request) in &cases {
        eprintln!("Rust fact parity: {name}");
        equal(&serde_json::to_vec(request).unwrap());
    }
    eprintln!("Rust fact parity: {} equal; 0 differences", cases.len());
}

fn hostile_gap(text: &str, reason: &str) {
    let root = repository();
    let prepared = LanguagePrepared::prepare(
        &identity(root.to_str().unwrap()),
        Some(1 << 26),
        None::<&fn() -> Duration>,
        false,
    )
    .unwrap();
    let request = prepared.request.request;
    let payload = serde_json::to_vec(&request).unwrap();
    let source = root.join("src/lib.rs");
    fs::write(&source, text).unwrap();
    equal(&payload);
    let collected = run::collect(Profile::Rust, &payload).unwrap();
    let coverage = &collected.reply().facts.coverage;
    assert!(!coverage.full_scope);
    assert!(coverage.gaps.iter().any(|gap| gap.title.contains(reason)));
}

#[test]
fn a_huge_rust_file_gives_a_named_size_gap() {
    hostile_gap(&" ".repeat(5 << 20), "Source file over the size limit");
}

#[test]
fn deeply_nested_rust_gives_a_named_nesting_gap() {
    let text = format!(
        "fn hostile() {{ {}0{}; }}",
        "(".repeat(300),
        ")".repeat(300)
    );
    hostile_gap(&text, "Brackets nest deeper than 256");
}

/// The validation table of the Rust collector (AD-688; `evaluate.py:1055-1056`, AD-604): the
/// sections `imports` and `unknowns`, optionally `calls` and `symbols`, no construct capability, and an
/// interface statement exactly with the routes feature.
#[test]
fn the_table_of_the_rust_collector_registers_its_sections_and_binds_the_interface() {
    use archkeel_facts::envelope::{ConstructCapability, ConstructSupport, SectionName};
    let root = repository();
    let scanned = scan(&identity(root.to_str().unwrap()), 1 << 26).unwrap();
    let payload = serde_json::to_vec(&scanned.request).unwrap();
    let reply = run::reply_of(Profile::Rust, &payload).unwrap();
    let refused = |reply: archkeel_facts::envelope::Reply| {
        archkeel_store::ingest_typed(reply)
            .err()
            .unwrap_or_default()
    };
    assert_eq!(refused(reply.clone()), "");
    let not_registered = "source sections or resolution features are not registered";
    let mut unknowns = reply.clone();
    unknowns
        .facts
        .capabilities
        .sections
        .retain(|name| *name != SectionName::Unknowns);
    unknowns
        .facts
        .sections
        .retain(|section| section.name() != "unknowns");
    assert_eq!(refused(unknowns), not_registered);
    let mut construct = reply.clone();
    construct
        .facts
        .capabilities
        .constructs
        .push(ConstructCapability {
            name: "assert".to_owned(),
            status: ConstructSupport::Supported,
        });
    assert_eq!(refused(construct), not_registered);
    let wire = serde_json::to_string(&reply)
        .unwrap()
        .replace("rust-item-routes-v2", "rust-item-routes-v1");
    let mut legacy: archkeel_facts::envelope::Reply = serde_json::from_str(&wire).unwrap();
    assert_eq!(refused(legacy.clone()), "");
    legacy.facts.profile_limits = reply.facts.profile_limits;
    assert_eq!(
        refused(legacy),
        "the interface statement does not cover separate named sites"
    );
    let mut routes = reply;
    routes.facts.capabilities.resolution_features.pop();
    if let Some(limits) = routes.facts.profile_limits.as_mut() {
        limits.dependency_symbols = archkeel_facts::envelope::LimitSupport::Unsupported;
    }
    assert_eq!(
        refused(routes),
        "an interface statement holds exactly with the feature rust-item-routes-v2"
    );
}
