// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// AD-406, issue #1095 slice 2: one producer, two validated doors.

use std::fs;
use std::path::Path;

use super::*;
use crate::tests::{commit, copy, identity, scan};
use archkeel_facts::door::Unavailability;
use archkeel_facts::envelope::{CollectionState, LimitSupport};
use archkeel_facts::type_reach::RefusalCause;
use serde_json::Value;

#[path = "rust_signature_tests.rs"]
mod signatures;

#[path = "rust_witness_tests.rs"]
mod witnesses;

pub(super) fn repository() -> crate::repository::tests::Scratch {
    let root = crate::repository::tests::scratch("rust");
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"example\"\nversion = \"0.0.0\"\n",
    )
    .unwrap();
    fs::write(root.join("src/lib.rs"), "pub fn example() {}\n").unwrap();
    fs::write(
        root.join("archkeel.toml"),
        "[scan]\nlanguage = \"rust\"\nroots = [\".\"]\nnamespace = \"app\"\n",
    )
    .unwrap();
    fs::write(root.join(".archkeel.json"), "{}").unwrap();
    commit(&root);
    root
}

pub(super) fn public_reply(request: &[u8]) -> archkeel_admission::Ingested {
    let mut request: Request = serde_json::from_slice(request).unwrap();
    request.validate().unwrap();
    if let Resolver::Rust(ref mut settings) = request.resolver {
        let root = crate::repository::Root::of(&request.source.root).unwrap();
        let mut cargo = crate::cargo_metadata::CargoMetadata::new();
        settings.cargo_metadata = cargo.snapshot_for_roots(&root, &request.scope.roots, &[]);
    }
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
    archkeel_admission::ingest_reply(&bytes, 1 << 30).unwrap()
}

fn equal(request: &[u8]) {
    let binary = public_reply(request);
    // The bytes of the real writer, read by the real admission reader: Facts 15, with no compiler facts.
    assert_eq!(
        binary.reply().protocol_version,
        archkeel_facts::envelope::ProtocolVersion::V15
    );
    let linked = run::collect(Profile::Rust, request).unwrap();
    // Linked-only route and scope states have no archive witness; all other facts remain equal.
    let mut stated = linked.reply().clone();
    let states = stated.facts.coverage.scope_states.take().unwrap();
    // The guarantee is the byte equality below. The source state of the linked reply follows the
    // coverage that the same facts state: the scanned tree can hold honest gaps (macros, derives).
    let source = if stated.facts.coverage.full_scope {
        CollectionState::Complete
    } else {
        CollectionState::Partial
    };
    assert_eq!(states.source, source);
    let limits = stated.facts.profile_limits.take().unwrap();
    assert_eq!(limits.interface_boundary, LimitSupport::Supported);
    assert_eq!(limits.dependency_symbols, LimitSupport::Supported);
    let features = &mut stated.facts.capabilities.resolution_features;
    assert_eq!(features.pop().as_deref(), Some("rust-item-routes-v2"));
    assert_eq!(
        serde_json::to_vec(&stated).unwrap(),
        serde_json::to_vec(binary.reply()).unwrap(),
        "both admission paths must keep byte-equal canonical facts"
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

/// A decoded reply is an observation without live authority, and it carries no written-site
/// inventory: only a collector in this process states one (AD-3429).
#[test]
fn a_decoded_reply_is_unlinked_and_cannot_carry_written_sites() {
    let root = repository();
    let scanned = scan(&identity(root.to_str().unwrap()), 1 << 26).unwrap();
    let live = &scanned.reply;
    let compressed = |value: &Value| {
        let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        serde_json::to_writer(&mut encoder, value).unwrap();
        encoder.finish().unwrap()
    };
    let mut bare = serde_json::to_value(live.reply()).unwrap();
    bare["facts"]
        .as_object_mut()
        .unwrap()
        .remove("written_sites");
    bare["facts"]
        .as_object_mut()
        .unwrap()
        .remove("scope_premise");
    let decoded = archkeel_admission::ingest_reply(&compressed(&bare), 1 << 26).unwrap();
    assert!(!decoded.linked());
    assert!(decoded.facts().written_sites.is_none());
    let mut carrying = bare.clone();
    carrying["facts"]["written_sites"] =
        serde_json::to_value(live.facts().written_sites.as_ref().unwrap()).unwrap();
    assert!(archkeel_admission::ingest_reply(&compressed(&carrying), 1 << 26).is_err());
    let mut bad_scope = bare;
    bad_scope["facts"]["scope_premise"] = serde_json::json!(42);
    assert!(archkeel_admission::ingest_reply(&compressed(&bad_scope), 1 << 26).is_err());
}

#[test]
fn written_sites_must_cite_existing_evidence() {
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
    let valid = archkeel_admission::ingest_typed(reply.clone()).unwrap();
    assert!(!valid.facts().written_sites.as_ref().unwrap().complete);
    reply.facts.written_sites.as_mut().unwrap().configurations[0].sites[0].evidence =
        "EVD-not-present".to_owned();
    let expected = "dangling source evidence reference: EVD-not-present";
    assert_eq!(
        archkeel_admission::ingest_typed(reply).err().as_deref(),
        Some(expected)
    );
}

#[test]
fn the_native_workspace_collects_without_a_shell_reply() {
    let root = crate::repository::tests::scratch("native");
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::create_dir_all(root.join("src/engine")).unwrap();
    for entry in fs::read_dir(&source).unwrap() {
        let entry = entry.unwrap();
        if entry.file_name() == "target" {
            continue;
        }
        let target = root.join("src/engine").join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
    // The root contract lives above `src/engine/`, not inside it.
    fs::copy(
        source.join("../../.archkeel.json"),
        root.join(".archkeel.json"),
    )
    .unwrap();
    commit(&root);
    let identity = Identity {
        config: "src/engine/archkeel.toml",
        ..identity(root.to_str().unwrap())
    };
    let scanned = scan(&identity, 1 << 26).unwrap();
    assert_eq!(scanned.profile, Profile::Rust);
    // Missing compiler facts leave a typed inventory gap.
    let facts = scanned.reply.facts();
    assert!(facts.scope_premise.is_some());
    let written = facts.written_sites.as_ref().unwrap();
    assert!(!written.complete);
    assert!(written.unavailable.is_some());
    assert!(
        scanned.reply.facts().files.len() > 200,
        "{} files",
        scanned.reply.facts().files.len()
    );
    equal(&serde_json::to_vec(&scanned.request).unwrap());
}

#[test]
fn the_rust_corpus_uses_byte_equal_facts_through_both_admission_paths() {
    // The Python corpus test keeps every materialized repository alive during this test.
    let Some(manifest) = std::env::var_os("ARCHKEEL_RUNNER_RUST_REQUESTS") else {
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
        &crate::ContractFiles::directory(&identity(root.to_str().unwrap()), 1 << 26, None).unwrap(),
        Some(1 << 26),
        None,
        false,
    )
    .unwrap();
    let request = prepared.request.request;
    let payload = serde_json::to_vec(&request).unwrap();
    let source = root.join("src/lib.rs");
    fs::write(&source, text).unwrap();
    equal(&payload);
    let collected = run::collect(Profile::Rust, &payload).unwrap();
    let coverage = &collected.facts().coverage;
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
        archkeel_admission::ingest_typed(reply)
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

#[test]
fn ignored_rust_inputs_cannot_hide_a_target_or_create_a_gap() {
    let root = repository();
    fs::write(root.join(".gitignore"), "alias\nscratch/\n").unwrap();
    let collect = || {
        let mut prepared = LanguagePrepared::prepare(
            &identity(root.to_str().unwrap()),
            &crate::ContractFiles::directory(&identity(root.to_str().unwrap()), 1 << 26, None)
                .unwrap(),
            Some(1 << 26),
            None,
            false,
        )
        .unwrap();
        prepared.disable_rustc_facts();
        let scanned = prepared.collect(None, false).unwrap();
        scanned.reply.reply().clone()
    };
    let before = collect();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("src", root.join("alias")).unwrap();
        assert_eq!(before, collect(), "ignored alias must not hide src/lib.rs");
    }
    fs::create_dir_all(root.join("scratch/src")).unwrap();
    fs::write(root.join("scratch/Cargo.toml"), "[package\n").unwrap();
    fs::write(root.join("scratch/src/lib.rs"), "pub fn visible() {}").unwrap();
    let deep = vec!["d"; 130].join("/");
    fs::create_dir_all(root.join("scratch").join(deep)).unwrap();
    assert_eq!(before, collect());
    fs::write(
        root.join("src/lib.rs"),
        "#[path = \"../scratch/src/lib.rs\"] pub mod generated;",
    )
    .unwrap();
    let after = collect();
    assert!(after
        .facts
        .coverage
        .selected_files
        .iter()
        .any(|file| file == "scratch/src/lib.rs"));
}

#[test]
fn disabled_verification_keeps_the_compiler_cause_without_rule_input() {
    let root = repository();
    let mut prepared = LanguagePrepared::prepare(
        &identity(root.to_str().unwrap()),
        &crate::ContractFiles::directory(&identity(root.to_str().unwrap()), 1 << 26, None).unwrap(),
        Some(1 << 26),
        None,
        true,
    )
    .expect("prepare rust repo");
    prepared.disable_rustc_facts();

    let scanned = prepared
        .collect(None, true)
        .expect("collect with rustc facts disabled");
    let facts = scanned.reply.facts();
    let written = facts.written_sites.as_ref().unwrap();
    assert!(!written.complete);
    assert_eq!(
        written.unavailable,
        Some(Unavailability::Failed {
            cause: RefusalCause::OperatorNotAllowed,
        })
    );
    assert_eq!(
        facts.coverage.scope_states.map(|s| s.windows),
        Some(CollectionState::Partial)
    );
    assert!(facts
        .coverage
        .gaps
        .iter()
        .any(|gap| gap.subjects.iter().any(|s| s == "rust_type_reach")));
    let calls = facts
        .indirect_calls
        .as_ref()
        .expect("explicit coverage gap");
    assert!(!calls.complete);
    assert!(calls.sites.is_empty());
    assert!(calls.provenance.is_none());
    assert!(calls.milliseconds.is_none());
}

#[test]
fn disabled_code_index_does_not_report_an_unrequested_compiler_run_as_failed() {
    let root = repository();
    let identity = identity(root.to_str().unwrap());
    let mut prepared = LanguagePrepared::prepare(
        &identity,
        &crate::ContractFiles::directory(&identity, 1 << 26, None).unwrap(),
        Some(1 << 26),
        None,
        true,
    )
    .unwrap();
    prepared
        .include_tests(
            "",
            crate::CodeIndex {
                navigation: Some(false),
            },
        )
        .unwrap();
    let scanned = prepared.collect_code(None).unwrap();
    let facts = scanned.reply.facts();
    let written = facts.written_sites.as_ref().unwrap();
    assert!(!written.complete);
    assert_eq!(written.unavailable, Some(Unavailability::NotConfigured));
    assert_eq!(
        facts.coverage.scope_states.map(|s| s.windows),
        Some(CollectionState::NotRequested)
    );
    assert!(facts.indirect_calls.is_none());
    assert!(!facts
        .coverage
        .gaps
        .iter()
        .any(|gap| gap.subjects.iter().any(|s| s == "rust_type_reach")));
}

#[test]
fn collection_commands_leave_other_arguments_to_core() {
    for args in [
        vec![],
        vec!["scan"],
        vec!["rust-navigation", "extra"],
        vec!["prepare-rustc-facts", "extra"],
    ] {
        let args: Vec<_> = args.into_iter().map(String::from).collect();
        let mut called = false;
        let result = crate::run_collection_command(&args, |_| {
            called = true;
            Err(std::io::ErrorKind::PermissionDenied.into())
        });
        assert!(result.is_none());
        assert!(!called);
    }
}

#[test]
fn a_refused_worker_limit_is_a_handled_error_before_input() {
    for (worker, limit) in [
        (
            "rust-navigation",
            archkeel_rust_collector::NAVIGATION_MEMORY_BYTES,
        ),
        (
            "java-navigation",
            archkeel_java_collector::NAVIGATION_MEMORY_BYTES,
        ),
    ] {
        let result = crate::run_collection_command(&[worker.to_owned()], |bytes| {
            assert_eq!(bytes, limit);
            Err(std::io::ErrorKind::PermissionDenied.into())
        });
        let error = result.expect("worker command").expect_err("limit refused");
        assert_eq!(error.kind(), std::io::ErrorKind::PermissionDenied);
    }
}
