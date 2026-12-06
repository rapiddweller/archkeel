// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Check the identity of a reply from the collector that runs in the core.

use archkeel_store::Ingested;
use serde_json::{json, Value};

use super::super::{in_process, CODE_DIGEST, PRODUCER_NOT_VERIFIED};

fn ingested(change: impl FnOnce(&mut Value)) -> Ingested {
    let reply = crate::engine::tests::golden_reply_with(change);
    archkeel_store::ingest_reply(&reply, 1 << 30).ok().unwrap()
}

fn ours(value: &mut Value) {
    value["facts"]["adapter"]["code_digest"] = json!(CODE_DIGEST);
}

#[test]
fn a_saved_rust_inventory_cannot_become_linked_coverage() -> Result<(), &'static str> {
    let root = super::attribute_repository("saved-rust-inventory");
    let identity = archkeel_collect::Identity {
        root: root.to_str().unwrap(),
        config: "archkeel.toml",
        discover_root: false,
        git_head: None,
        dirty: None,
    };
    let scanned = archkeel_collect::LanguagePrepared::prepare(
        &identity,
        None,
        None::<&fn() -> std::time::Duration>,
        false,
    )
    .unwrap()
    .collect(None::<&fn() -> std::time::Duration>, false)
    .unwrap();
    let mut reply = scanned.reply.reply().clone();
    let evidence = reply.facts.evidence.first().unwrap().id.as_str().to_owned();
    reply.facts.written_sites = Some(archkeel_facts::door::WrittenSites {
        complete: true,
        configurations: vec![archkeel_facts::door::Configuration {
            sites: vec![archkeel_facts::door::Site {
                source: "app.example".to_owned(),
                target_kind: None,
                other_crate: false,
                evidence,
                identity: None,
                used: archkeel_facts::door::Use::Unresolved(
                    archkeel_facts::door::UnresolvedCause::GenericOrVirtual,
                ),
            }],
            ..Default::default()
        }],
        ..Default::default()
    });
    let live = archkeel_store::ingest_typed(reply).unwrap();
    let saved =
        archkeel_store::ingest_reply(&archkeel_store::save_reply(&live).unwrap(), 1 << 26).unwrap();
    assert!(live.linked());
    assert!(!saved.linked());
    assert_eq!(
        saved.reply().facts.written_sites,
        live.reply().facts.written_sites
    );
    let standard =
        archkeel_store::standard_library(&live.reply().facts.validation.standard_library)
            .into_iter()
            .map(str::to_owned)
            .collect();
    let settings = archkeel_model::Settings::new(
        "app".to_owned(),
        live.reply().facts.profile.as_str().to_owned(),
        standard,
    )
    .with_producer(archkeel_model::Producer::Trusted);
    let live_graph = archkeel_model::Graph::derive(&live, settings.clone()).unwrap();
    let saved_graph = archkeel_model::Graph::derive(&saved, settings).unwrap();
    assert!(live_graph.written_doors().unwrap().complete());
    assert!(saved_graph.written_doors().is_none());
    let contract = std::fs::read(root.join("architecture-contract.json")).unwrap();
    let archkeel_contract::ParsedContract::Complete(contract) =
        archkeel_contract::parse(&contract).unwrap()
    else {
        return Err("complete contract");
    };
    let model = archkeel_model::Model::of(&contract, saved_graph, None).unwrap();
    let outcomes = archkeel_eval::evaluate(&model, None);
    let rule = outcomes
        .iter()
        .find(|row| row.rule() == "NO-HIDDEN")
        .unwrap();
    assert_eq!(rule.decision().verdict(), &archkeel_eval::Verdict::Unknown);
    Ok(())
}

#[test]
#[ignore = "requires retained compiler receipts and the pinned Rust toolchain"]
fn real_compiler_inventory_is_saved_without_verdict_authority() -> Result<(), &'static str> {
    use archkeel_facts::envelope::Dirty;
    use archkeel_facts::request::{RustRequest, RustSettings, Scope, Snapshot};
    use archkeel_facts::type_reach::{
        AnalysisReceipts, AnalysisRun, CompilerReceipts, CompilerRun, Config,
    };

    let fixture = std::path::PathBuf::from(std::env::var("ARCHKEEL_REAL_RECEIPTS").unwrap());
    let root = fixture.join("repo").canonicalize().unwrap();
    let receipt_dir = fixture.join("receipts");
    let header =
        std::fs::read_to_string(receipt_dir.join("default/app-1b539c5c529380d7.jsonl")).unwrap();
    let header: Value = serde_json::from_str(header.lines().next().unwrap()).unwrap();
    let string = |key: &str| header[key].as_str().unwrap().to_owned();
    let rustc = std::process::Command::new("rustup")
        .args(["run", "1.97.0", "rustc", "-vV"])
        .output()
        .unwrap();
    assert!(rustc.status.success());
    assert_eq!(String::from_utf8(rustc.stdout).unwrap(), string("rustc"));
    let lock = archkeel_facts::identity::sha256_hex(
        &std::fs::read(root.join("crates/Cargo.lock")).unwrap(),
    );
    assert_eq!(lock, string("cargo_lock_sha256"));
    let driver = string("driver_sha256");
    check_driver_sources(&fixture, &driver);
    let run = |config: Config, release: bool| {
        let dir = if release {
            receipt_dir.join("indirect")
        } else {
            receipt_dir.clone()
        };
        let units = if release {
            vec!["app-0738b9b2634175b9".to_owned()]
        } else {
            vec![
                "app-1b539c5c529380d7".to_owned(),
                "app-fe579ab7ce823e1c-test".to_owned(),
            ]
        };
        CompilerRun {
            dir: dir.join(config.cfg_name()),
            config,
            units,
        }
    };
    let receipts = CompilerReceipts {
        rustc: string("rustc"),
        target_triple: string("target_triple"),
        driver_sha256: driver,
        cargo_lock_sha256: lock,
        members: vec!["crates/app/".to_owned()],
        runs: vec![
            run(Config::Default, false),
            run(Config::NoDefaultFeatures, false),
            run(Config::AllFeatures, false),
        ],
        analysis: AnalysisReceipts {
            runs: vec![
                Config::Default,
                Config::NoDefaultFeatures,
                Config::AllFeatures,
            ]
            .into_iter()
            .map(|config| AnalysisRun {
                run: run(config, true),
                complete: true,
            })
            .collect(),
            complete: true,
            milliseconds: None,
        },
    };
    let request = RustRequest {
        protocol_version: archkeel_facts::protocol::Version::V9,
        snapshot: Snapshot {
            root: root.to_string_lossy().into_owned(),
            git_head: "a".repeat(40),
            dirty: Dirty::Known(false),
        },
        scope: Scope {
            roots: vec!["crates".to_owned()],
            namespace: "app".to_owned(),
            exclude_test_sources: Some(true),
        },
        resolver: RustSettings {},
    };
    check_saved_compiler_inventory(&request, &receipts)
}

fn check_saved_compiler_inventory(
    request: &archkeel_facts::request::RustRequest,
    receipts: &archkeel_facts::type_reach::CompilerReceipts,
) -> Result<(), &'static str> {
    let release: Vec<_> = receipts
        .analysis
        .runs
        .iter()
        .map(|entry| {
            (
                entry.run.config.clone(),
                entry
                    .run
                    .units
                    .iter()
                    .map(|unit| {
                        (
                            unit.clone(),
                            std::fs::read_to_string(entry.run.dir.join(format!("{unit}.jsonl")))
                                .unwrap(),
                        )
                    })
                    .collect(),
            )
        })
        .collect();
    let reply = archkeel_rust_collector::typed_reply(
        request,
        archkeel_rust_collector::provenance(),
        request.protocol_version,
        Some(Ok(receipts)),
        None,
        &release,
    )
    .unwrap();
    assert_eq!(reply.facts.profile, archkeel_facts::envelope::Profile::Rust);
    let inventory = reply.facts.written_sites.as_ref().unwrap();
    assert!(inventory.complete, "{inventory:?}");
    assert!(inventory
        .configurations
        .iter()
        .any(|config| !config.sites.is_empty()));
    let live = archkeel_store::ingest_typed(reply).unwrap();
    let saved =
        archkeel_store::ingest_reply(&archkeel_store::save_reply(&live).unwrap(), 1 << 26).unwrap();
    assert_eq!(
        live.reply().facts.written_sites,
        saved.reply().facts.written_sites
    );
    assert!(!saved.linked());
    saved_inventory_cannot_decide(&saved)
}

fn saved_inventory_cannot_decide(saved: &Ingested) -> Result<(), &'static str> {
    use archkeel_facts::envelope::Profile;
    let contract = serde_json::json!({"schema_version":"2.1.0", "components":[],
        "rules":[{"id":"NO-EDGE", "kind":"forbidden_dependency", "source":"app.app.caller",
        "target":"app.app.base", "include_type_checking":true, "rationale":"Check the door.",
        "provenance":["test"], "decided_by":"architect"}]});
    let archkeel_contract::ParsedContract::Complete(contract) =
        archkeel_contract::parse(contract.to_string().as_bytes()).unwrap()
    else {
        return Err("contract");
    };
    let settings = archkeel_model::Settings::new(
        "app".to_owned(),
        Profile::Rust.as_str().to_owned(),
        archkeel_store::standard_library(Profile::Rust.as_str())
            .into_iter()
            .map(str::to_owned)
            .collect(),
    )
    .with_producer(archkeel_model::Producer::Trusted);
    let model = archkeel_model::Model::derive(&contract, saved, settings).unwrap();
    let outcomes = archkeel_eval::evaluate(&model, None);
    assert_eq!(
        outcomes
            .iter()
            .find(|row| row.rule() == "NO-EDGE")
            .unwrap()
            .decision()
            .verdict(),
        &archkeel_eval::Verdict::Unknown
    );
    Ok(())
}

fn check_driver_sources(fixture: &std::path::Path, driver: &str) {
    let driver_path = fixture.join("cache").join(format!("1.97.0-{driver}"));
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/rustc-facts");
    let mut names = vec![
        "Cargo.toml".to_owned(),
        "Cargo.lock".to_owned(),
        "rust-toolchain.toml".to_owned(),
    ];
    let mut source_names: Vec<_> = std::fs::read_dir(source.join("src"))
        .unwrap()
        .map(|entry| format!("src/{}", entry.unwrap().file_name().to_string_lossy()))
        .collect();
    source_names.sort();
    names.extend(source_names);
    let mut content = Vec::new();
    for name in names {
        let text = std::fs::read(source.join(&name)).unwrap();
        assert_eq!(text, std::fs::read(driver_path.join(&name)).unwrap());
        content.extend_from_slice(format!("{name}\0{}\0", text.len()).as_bytes());
        content.extend_from_slice(&text);
    }
    assert_eq!(archkeel_facts::identity::sha256_hex(&content), driver);
}

#[test]
fn the_in_process_trust_needs_the_profile_the_adapter_and_the_digest_of_this_build() {
    let trust = |profile, reply: &Ingested| {
        in_process(profile, Default::default())("shop".to_owned(), Some(reply))
    };
    assert_eq!(
        trust("archkeel-typescript-imports", &ingested(ours)).gap,
        None
    );
    let refused = [
        trust("archkeel-typescript-imports", &ingested(|_| {})),
        trust("archkeel-rust-imports", &ingested(ours)),
        trust(
            "archkeel-typescript-imports",
            &ingested(|value| {
                ours(value);
                value["facts"]["adapter"]["name"] = json!("archkeel-rust-imports");
            }),
        ),
    ];
    for trust in refused {
        let gap = trust.gap.unwrap_or_default();
        assert!(gap.starts_with(PRODUCER_NOT_VERIFIED), "{gap}");
    }
}

/// AD-406 review F2: a reply of another profile that names the adapter of the profile that ran
/// and the code digest of this build. The store accepts it (it holds the registered Rust set), so
/// the profile compare of `in_process` is the only check that refuses it.
#[test]
fn the_in_process_trust_refuses_a_reply_of_another_profile_with_the_adapter_of_this_one() {
    let foreign = ingested(|value| {
        ours(value);
        value["facts"]["profile"] = json!("archkeel-rust-imports");
        // The table of the Rust collector registers this set (AD-688).
        value["facts"]["validation"]["registered"] = json!([{
            "sections": ["imports", "unknowns", "symbols"], "optional_sections": [],
            "features": ["rust-crate-edges"], "optional_features": [], "constructs": []}]);
        value["facts"]["capabilities"]["resolution_features"] = json!(["rust-crate-edges"]);
        value["facts"]["capabilities"]["constructs"] = json!([]);
        let kept = ["imports", "symbols", "unknowns"];
        let facts = &mut value["facts"];
        if let Some(sections) = facts["sections"].as_array_mut() {
            sections.retain(|section| kept.iter().any(|name| section["name"] == *name));
            sections
                .iter_mut()
                .filter_map(|section| section["records"].as_array_mut())
                .flatten()
                .for_each(|record| record["fact_ids"] = json!([]));
        }
        facts["capabilities"]["sections"] = json!(kept);
    });
    assert_eq!(
        foreign.reply().facts.adapter.name,
        "archkeel-typescript-imports"
    );
    let gap = in_process("archkeel-typescript-imports", Default::default())(
        "shop".to_owned(),
        Some(&foreign),
    )
    .gap;
    assert!(gap.is_some_and(|gap| gap.starts_with(PRODUCER_NOT_VERIFIED)));
}
