// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_contract::testing::{node, tree};
use archkeel_facts::data::{CallableData, Declared};
use archkeel_facts::envelope::Profile;
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName, PackageName};
use archkeel_facts::nested::VisibilityDetail;
use archkeel_facts::sections::Section;
use archkeel_facts::vocab::{Area, EvidenceClass};
use archkeel_facts::Record;
use archkeel_facts::SymbolFact;
use archkeel_model::{Graph, Model, Need, Needs, Producer, Settings};
use serde_json::json;

use crate::evidence_scope_tests::{base_reply, evidence_for, CONTRACT_PATH};
use crate::rule_kind_tests::rule;
use crate::tree_tests::verdict;
use crate::violation::Violation;

fn rust_fn(
    id: &str,
    module: &str,
    name: &str,
    visibility: &str,
    basis: &str,
    evd: &str,
) -> Record<SymbolFact> {
    let header = Declared {
        module: ModuleName::new(module),
        package: PackageName::new("native"),
        name: name.to_owned(),
        qualified_name: format!("{module}.{name}"),
        parent: None,
        lexical_parent_id: None,
        unique: true,
        visibility: VisibilityDetail {
            basis: basis.to_owned(),
            kind: visibility.to_owned(),
            spelling: visibility.to_owned(),
        },
    };
    Record {
        id: FactId::new(id),
        evidence_class: EvidenceClass::Fact,
        area: Area::Source,
        title: format!("{module}.{name} declaration"),
        subjects: vec![format!("{module}.{name}")],
        evidence_ids: vec![EvidenceId::new(evd)],
        fact_ids: Vec::new(),
        data: SymbolFact::Function(CallableData::declared(header, None)),
    }
}

#[test]
fn a_named_port_uses_collector_visibility_in_every_profile() {
    let mut provider = node("provider");
    provider["provides"] = json!([{
        "id":"api", "operations":[{"name":"make","binding":"app.api:_make"}]
    }]);
    let built = tree(&[("", node("sys")), ("src", provider)]).unwrap();
    let unknown = Err(archkeel_model::InterfaceGap::PublicationSurface);
    for (profile, visibility, basis, allowed) in [
        (Profile::Python, "private", "convention", Ok(false)),
        (Profile::Dart, "private", "language", Ok(false)),
        (Profile::TypeScript, "public", "declared", Ok(true)),
        (Profile::Rust, "public", "declared", Ok(true)),
        (Profile::Java, "public", "syntax", Ok(true)),
        (Profile::Kotlin, "public", "syntax", Ok(true)),
        (Profile::TypeScript, "private", "declared", Ok(false)),
        (Profile::TypeScript, "unknown", "declared", unknown),
        (
            Profile::Rust,
            "public",
            VisibilityDetail::UNREAD_NAME,
            unknown,
        ),
    ] {
        let mut reply = base_reply(profile, "src", &[("FILE-api", "src/api", "app.api", "app")]);
        let symbol = rust_fn(
            "SYM-1",
            "app.api",
            "_make",
            visibility,
            basis,
            "EVD-FILE-api",
        );
        reply
            .facts
            .sections
            .retain(|section| !matches!(section, Section::Symbols(_)));
        reply.facts.sections.push(Section::Symbols(vec![symbol]));
        let ingested = archkeel_admission::ingest_typed(reply).unwrap();
        let settings = Settings::new(
            "app".to_owned(),
            Some(profile.analysis_capabilities()),
            Vec::new(),
        )
        .with_roots(vec!["src".to_owned()])
        .with_producer(Producer::Trusted);
        let graph =
            Graph::derive_for(&ingested, settings, &Needs::default(), Default::default()).unwrap();
        let model = Model::of_directories(built.comparison(), graph, None)
            .map_err(|r| r.1)
            .unwrap();
        let components: Vec<_> = model.component_rows().cloned().collect();
        let provider = components
            .iter()
            .find(|c| c.label().as_text() == "provider")
            .unwrap();
        assert_eq!(
            crate::crossing::covers_port(&model, provider, "app.api", "_make"),
            allowed,
            "{profile:?}"
        );
        let findings = crate::hygiene_refs::public(&components, Some(&model));
        assert_eq!(
            findings
                .iter()
                .any(|f| f.0 == archkeel_facts::reason::GapKind::ReferencePublicUnderscore),
            visibility == "private",
            "{profile:?}"
        );
    }
}

fn eval_rust_boundary(symbols: Vec<Record<SymbolFact>>) -> Vec<crate::Outcome> {
    let mut root = node("sys");
    root["rules"] = json!([rule("BOUNDARY", "interface_boundary", json!({}))]);
    let mut provider = node("provider");
    provider["provides"] = json!([{
        "id": "api",
        "operations": [{"name": "charge", "binding": "native.provider:charge"}]
    }]);
    let root_bytes = root.to_string().into_bytes();
    let built = tree(&[("", root), ("crates/provider", provider)]).expect("tree");
    let mut reply = base_reply(
        Profile::Rust,
        "crates",
        &[
            (
                "FILE-lib",
                "crates/provider/src/lib.rs",
                "native.provider",
                "native",
            ),
            (
                "FILE-int",
                "crates/provider/src/internal.rs",
                "native.provider.internal",
                "native",
            ),
        ],
    );
    reply.facts.files[0].publication = Some(archkeel_facts::envelope::Publication::PublicItems);
    reply.facts.files[1].publication = Some(archkeel_facts::envelope::Publication::ImportsOnly);
    reply
        .facts
        .evidence
        .push(evidence_for("EVD-fn", "crates/provider/src/lib.rs"));
    reply
        .facts
        .evidence
        .push(evidence_for("EVD-int", "crates/provider/src/internal.rs"));
    reply
        .facts
        .sections
        .retain(|section| !matches!(section, Section::Symbols(_)));
    reply.facts.sections.push(Section::Symbols(symbols));
    let ingested = archkeel_admission::ingest_typed(reply).expect("rust reply ingests");
    let settings = Settings::new(
        "native".to_owned(),
        Some(Profile::Rust.analysis_capabilities()),
        Vec::new(),
    )
    .with_roots(vec!["crates".to_owned()])
    .with_producer(Producer::Trusted)
    .with_contract_source(CONTRACT_PATH, &root_bytes);
    let graph = Graph::derive_for(
        &ingested,
        settings,
        &Needs::from_reasons([Need::InterfaceBoundary]),
        Default::default(),
    )
    .expect("graph");
    let model = Model::of_directories(built.comparison(), graph, None)
        .map_err(|r| r.1)
        .expect("model");
    crate::evaluate(&model, None)
}

/// CE1: unimported `pub fn extra_undeclared()` in `provider/src/lib.rs` MUST FAIL `BOUNDARY`,
/// while `pub(crate)` in `lib.rs` and `pub fn` in a private submodule (`internal.rs`) PASS,
/// and an unread macro-generated public item holds `UNKNOWN` (never false PASS).
#[test]
fn ce1_rust_direct_crate_root_pub_fails_and_internal_or_package_vis_passes() {
    let with_extra = eval_rust_boundary(vec![
        rust_fn(
            "SYM-1",
            "native.provider",
            "charge",
            "public",
            "declared",
            "EVD-fn",
        ),
        rust_fn(
            "SYM-2",
            "native.provider",
            "extra_undeclared",
            "public",
            "declared",
            "EVD-fn",
        ),
    ]);
    assert_eq!(verdict(&with_extra, "BOUNDARY").0, "FAIL");
    let names: Vec<String> = with_extra
        .iter()
        .flat_map(|o| o.violations())
        .filter_map(|v| match v {
            Violation::Publication(p) => Some(format!("{}:{}", p.cited.source_module, p.name)),
            _ => None,
        })
        .collect();
    assert_eq!(names, ["native.provider:extra_undeclared"]);

    let clean = eval_rust_boundary(vec![
        rust_fn(
            "SYM-1",
            "native.provider",
            "charge",
            "public",
            "declared",
            "EVD-fn",
        ),
        rust_fn(
            "SYM-2",
            "native.provider",
            "crate_only",
            "package",
            "declared",
            "EVD-fn",
        ),
        rust_fn(
            "SYM-3",
            "native.provider.internal",
            "helper",
            "public",
            "declared",
            "EVD-int",
        ),
    ]);
    assert_eq!(verdict(&clean, "BOUNDARY").0, "PASS");

    let unread_macro = eval_rust_boundary(vec![
        rust_fn(
            "SYM-1",
            "native.provider",
            "charge",
            "public",
            "declared",
            "EVD-fn",
        ),
        rust_fn(
            "SYM-2",
            "native.provider",
            "$n",
            "public",
            "macro_call",
            "EVD-fn",
        ),
    ]);
    assert_eq!(verdict(&unread_macro, "BOUNDARY").0, "UNKNOWN");
}
