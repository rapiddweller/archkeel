// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Extended multi-language rule-evidence scoping controls covering:
//! - `unused_public` (Python-only items must not inherit Rust's `signatures_need_public_types` or
//!   Rust's unresolved written sites; unused Python classes stay FAIL, used stay PASS).
//! - `no_component_cycles` scoped to directory components (`components: ["py"]`).
//! - `complete_requires` on mixed Python + Rust (clean Rust `written_doors` must NOT suppress a
//!   Python coverage gap).
//! - `signature_conformity` scoped to Python bindings (unrelated Rust gaps do not block it).

use archkeel_contract::testing::{node, tree};
use archkeel_facts::envelope::{Profile, Target};
use archkeel_facts::ids::{EvidenceId, FactId};
use archkeel_facts::sections::Section;
use archkeel_model::{Graph, Model, Need, Needs, Producer, Settings, TrojanHorses};
use serde_json::{json, Value};

use crate::evidence_scope_tests::{
    add_import, add_whole_scope_gap, base_reply, evaluate_mixed, evidence_for, rust_graph,
    PythonOpts, RustOpts, CONTRACT_PATH,
};
use crate::rule_kind_tests::rule;
use crate::tree_tests::verdict;

fn add_python_class(
    reply: &mut archkeel_facts::envelope::Reply,
    id: &str,
    evd: &str,
    path: &str,
    module: &str,
    name: &str,
) {
    let template = crate::tests::reply(|_| {})
        .expect("base reply")
        .reply()
        .facts
        .sections
        .iter()
        .find_map(|section| match section {
            Section::Symbols(records) => records
                .iter()
                .find(|record| matches!(record.payload(), archkeel_facts::SymbolFact::Class(_)))
                .cloned(),
            _ => None,
        })
        .expect("template class record");
    let mut value = serde_json::to_value(&template).expect("serialize template class");
    let qname = format!("{module}.{name}");
    value["id"] = json!(id);
    value["title"] = json!(format!("{module}:{name}"));
    value["subjects"] = json!([qname]);
    value["evidence_ids"] = json!([evd]);
    value["data"]["module"] = json!(module);
    value["data"]["name"] = json!(name);
    value["data"]["qualified_name"] = json!(qname);
    value["data"]["parent"] = Value::Null;
    value["data"]["visibility_detail"]["kind"] = json!("public");
    value["data"]["visibility_detail"]["basis"] = json!("declared");
    let record = serde_json::from_value(value).expect("deserialize class record");
    reply.facts.evidence.push(evidence_for(evd, path));
    for section in &mut reply.facts.sections {
        if let Section::Symbols(records) = section {
            records.push(record);
            break;
        }
    }
}

fn add_python_fn(
    reply: &mut archkeel_facts::envelope::Reply,
    id: &str,
    evd: &str,
    path: &str,
    module: &str,
    name: &str,
) {
    let template = crate::tests::reply(|_| {})
        .expect("base reply")
        .reply()
        .facts
        .sections
        .iter()
        .find_map(|section| match section {
            Section::Symbols(records) => records
                .iter()
                .find(|record| matches!(record.payload(), archkeel_facts::SymbolFact::Function(_)))
                .cloned(),
            _ => None,
        })
        .expect("template function record");
    let mut value = serde_json::to_value(&template).expect("serialize template fn");
    let qname = format!("{module}.{name}");
    value["id"] = json!(id);
    value["title"] = json!(format!("{module}:{name}"));
    value["subjects"] = json!([qname]);
    value["evidence_ids"] = json!([evd]);
    value["data"]["module"] = json!(module);
    value["data"]["name"] = json!(name);
    value["data"]["qualified_name"] = json!(qname);
    value["data"]["parent"] = Value::Null;
    value["data"]["visibility_detail"]["kind"] = json!("public");
    value["data"]["visibility_detail"]["basis"] = json!("declared");
    value["data"]["parameters"] = json!([]);
    value["data"]["returns"] = json!("bool");
    let record = serde_json::from_value(value).expect("deserialize fn record");
    reply.facts.evidence.push(evidence_for(evd, path));
    for section in &mut reply.facts.sections {
        if let Section::Symbols(records) = section {
            records.push(record);
            break;
        }
    }
}

fn set_last_import_symbol(reply: &mut archkeel_facts::envelope::Reply, symbol: &str) {
    let last = reply
        .facts
        .sections
        .iter_mut()
        .find_map(|section| match section {
            Section::Imports(records) => records.last_mut(),
            _ => None,
        });
    if let Some(record) = last {
        if let archkeel_facts::sections::ImportFact::Import(data) = &mut record.data {
            data.symbol = Some(symbol.to_owned());
            data.symbols_known = true;
        }
    }
}

fn rust_graph_with_needs(opts: &RustOpts, canonical: &[u8], needs: &Needs) -> Graph {
    let mut rs_reply = base_reply(
        Profile::Rust,
        "rs",
        &[("FILE-rs-a", "rs/lib.rs", "native.crate_a", "native")],
    );
    if opts.unresolved_written {
        rs_reply
            .facts
            .evidence
            .push(evidence_for("EVD-rs-site", "rs/lib.rs"));
        if let Some(written) = &mut rs_reply.facts.written_sites {
            written.configurations[0]
                .sites
                .push(archkeel_facts::door::Site {
                    source: "native.crate_a".to_owned(),
                    target_kind: None,
                    other_crate: false,
                    evidence: "EVD-rs-site".to_owned(),
                    identity: None,
                    used: archkeel_facts::door::Use::Unresolved(
                        archkeel_facts::door::UnresolvedCause::UnlocatedSpan,
                    ),
                });
        }
    }
    if opts.coverage_gap {
        add_whole_scope_gap(&mut rs_reply, "EVD-rs-gap", "rs/lib.rs", "native.crate_a");
    }
    let rs_ingested = archkeel_admission::ingest_typed(rs_reply).expect("rust reply");
    let rs_settings = Settings::new(
        "native".to_owned(),
        Some(Profile::Rust.analysis_capabilities()),
        vec![],
    )
    .with_roots(vec!["rs".to_owned()])
    .with_producer(Producer::Trusted)
    .with_contract_source(CONTRACT_PATH, canonical);
    Graph::derive_for(&rs_ingested, rs_settings, needs, TrojanHorses::default())
        .expect("rust graph")
}

fn evaluate_unused_public_mixed(
    py_widget_used: bool,
    py_coverage_gap: bool,
    rs_opts: &RustOpts,
) -> Vec<crate::Outcome> {
    let model = unused_public_model(
        py_widget_used,
        py_coverage_gap,
        rs_opts,
        json!({"source": "pyapp"}),
    );
    crate::evaluate(&model, None)
}

pub(super) fn unused_public_model(
    py_widget_used: bool,
    py_coverage_gap: bool,
    rs_opts: &RustOpts,
    spec: Value,
) -> Model {
    let mut root = node("sys");
    root["rules"] = json!([rule("PY-UNUSED", "unused_public", spec)]);
    let mut py_a = node("py_a");
    py_a["provides"] =
        json!([{"id": "pub", "operations": [{"name": "widget", "binding": "pyapp.a:Widget"}]}]);
    let py_b = node("py_b");
    let rs = node("rs");
    let root_bytes = root.to_string().into_bytes();
    let built = tree(&[("", root), ("py/a", py_a), ("py/b", py_b), ("rs", rs)]).expect("tree");
    let contract = built.comparison().clone();

    let mut py_reply = base_reply(
        Profile::Python,
        "py",
        &[
            ("FILE-py-a", "py/a/mod.py", "pyapp.a", "pyapp"),
            ("FILE-py-b", "py/b/mod.py", "pyapp.b", "pyapp"),
        ],
    );
    add_python_class(
        &mut py_reply,
        "SYM-widget",
        "EVD-widget",
        "py/a/mod.py",
        "pyapp.a",
        "Widget",
    );
    if py_widget_used {
        add_import(
            &mut py_reply,
            "IMP-py-use",
            "EVD-py-use",
            "py/b/mod.py",
            "pyapp.b",
            "pyapp.a",
            "pyapp",
            Target::Local {
                import_id: FactId::new("IMP-py-use"),
                file: "py/a/mod.py".to_owned(),
                module: archkeel_facts::ids::ModuleName::new("pyapp.a"),
                runtime_file: None,
                declaration_file: None,
            },
        );
        set_last_import_symbol(&mut py_reply, "Widget");
    }
    if py_coverage_gap {
        add_whole_scope_gap(&mut py_reply, "EVD-py-gap", "py/a/mod.py", "pyapp.a");
    }
    let needs = Needs::from_reasons([Need::UnusedPublic]);
    let py_ingested = archkeel_admission::ingest_typed(py_reply).expect("python reply");
    let py_settings = Settings::new(
        "pyapp".to_owned(),
        Some(Profile::Python.analysis_capabilities()),
        vec![],
    )
    .with_roots(vec!["py".to_owned()])
    .with_producer(Producer::Trusted)
    .with_contract_source(CONTRACT_PATH, &root_bytes);
    let py_g = Graph::derive_for(&py_ingested, py_settings, &needs, TrojanHorses::default())
        .expect("python graph");
    let rs_g = rust_graph_with_needs(rs_opts, &root_bytes, &needs);

    let graph = Graph::join(vec![py_g, rs_g]).expect("profiles join");
    Model::of_directories(&contract, graph, None)
        .map_err(|refused| refused.1)
        .expect("model derives")
}

#[test]
fn python_unused_public_ignores_unrelated_rust_written_and_signature_gaps() {
    let dirty_rust = RustOpts {
        unresolved_written: true,
        coverage_gap: true,
        ext_from_rust: false,
    };
    // Used Python class passes despite Rust unresolved written sites and Rust signature rules.
    let used = evaluate_unused_public_mixed(true, false, &dirty_rust);
    assert_eq!(verdict(&used, "PY-UNUSED"), ("PASS".to_owned(), None));

    // Unused Python class is FAIL, NOT downgraded to UNKNOWN by Rust's signatures_need_public_types
    // or Rust's unresolved written sites.
    let unused = evaluate_unused_public_mixed(false, false, &dirty_rust);
    assert_eq!(verdict(&unused, "PY-UNUSED").0, "FAIL");

    // Relevant Python coverage gap holds a clean Python unused_public as UNKNOWN...
    let py_gap_clean = evaluate_unused_public_mixed(true, true, &RustOpts::default());
    assert_eq!(verdict(&py_gap_clean, "PY-UNUSED").0, "UNKNOWN");

    // A Python coverage gap can hide a static user, so unused_public yields UNKNOWN (#3222).
    let py_gap_fail = evaluate_unused_public_mixed(false, true, &RustOpts::default());
    assert_eq!(verdict(&py_gap_fail, "PY-UNUSED").0, "UNKNOWN");
}

#[test]
fn scoped_directory_component_cycles_ignore_unrelated_rust_gaps() {
    let rules = vec![rule(
        "PY-CYCLES",
        "no_component_cycles",
        json!({"level": "module", "components": ["py"]}),
    )];
    let dirty_rust = RustOpts {
        unresolved_written: true,
        coverage_gap: true,
        ext_from_rust: false,
    };
    let clean = evaluate_mixed(&PythonOpts::default(), &dirty_rust, rules.clone(), false);
    assert_eq!(verdict(&clean, "PY-CYCLES"), ("PASS".to_owned(), None));

    let py_gap = evaluate_mixed(
        &PythonOpts {
            coverage_gap: true,
            ..PythonOpts::default()
        },
        &RustOpts::default(),
        rules,
        false,
    );
    assert_eq!(verdict(&py_gap, "PY-CYCLES").0, "UNKNOWN");
}

#[test]
fn mixed_complete_requires_still_holds_on_python_gap_when_rust_written_doors_are_clean() {
    // Rust has clean written_doors (`complete: true`, 0 unresolved sites), but Python has a
    // whole-scope coverage gap. `REQUIRES` MUST stay UNKNOWN (never falsely PASS).
    let rules = vec![rule("REQUIRES", "complete_requires", json!({}))];
    let outcomes = evaluate_mixed(
        &PythonOpts {
            coverage_gap: true,
            ..PythonOpts::default()
        },
        &RustOpts::default(),
        rules,
        false,
    );
    assert_eq!(verdict(&outcomes, "REQUIRES").0, "UNKNOWN");
}

#[test]
fn signature_conformity_scoped_to_python_bindings_ignores_unrelated_rust_gaps() {
    let mut root = node("sys");
    root["rules"] = json!([rule("SIG-CONF", "signature_conformity", json!({}))]);
    let mut py = node("py");
    py["provides"] = json!([{
        "id": "public",
        "operations": [{
            "name": "op",
            "binding": "pyapp.a:op",
            "signature": {"parameters": [], "returns": "bool"}
        }]
    }]);
    let rs = node("rs");
    let root_bytes = root.to_string().into_bytes();
    let built = tree(&[("", root), ("py", py), ("rs", rs)]).expect("tree");
    let contract = built.comparison().clone();

    let mut py_reply = base_reply(
        Profile::Python,
        "py",
        &[("FILE-py-a", "py/a.py", "pyapp.a", "pyapp")],
    );
    add_python_fn(
        &mut py_reply,
        "SYM-op",
        "EVD-op",
        "py/a.py",
        "pyapp.a",
        "op",
    );
    let needs = Needs::from_reasons([Need::SignatureConformity]);
    let py_ingested = archkeel_admission::ingest_typed(py_reply).expect("python reply");
    let py_settings = Settings::new(
        "pyapp".to_owned(),
        Some(Profile::Python.analysis_capabilities()),
        vec![],
    )
    .with_roots(vec!["py".to_owned()])
    .with_producer(Producer::Trusted)
    .with_contract_source(CONTRACT_PATH, &root_bytes);
    let py_g = Graph::derive_for(&py_ingested, py_settings, &needs, TrojanHorses::default())
        .expect("python graph");

    let rs_g = rust_graph(
        &RustOpts {
            unresolved_written: true,
            coverage_gap: true,
            ext_from_rust: false,
        },
        &root_bytes,
    );
    let graph = Graph::join(vec![py_g, rs_g]).expect("profiles join");
    let model = Model::of_directories(&contract, graph, None)
        .map_err(|refused| refused.1)
        .expect("model derives");
    let outcomes = crate::evaluate(&model, None);
    let sig = crate::tree_tests::find(&outcomes, "SIG-CONF").expect("SIG-CONF outcome");
    // Unrelated Rust coverage gaps and unresolved Rust written sites must NOT appear in SIG-CONF holds.
    for hold in sig.result().holds() {
        let text = hold.to_string();
        assert!(
            !text.contains("coverage gaps") && !text.contains("written sites"),
            "unexpected Rust hold on Python signature_conformity: {text}"
        );
    }
    let _ = EvidenceId::new("EVD-op");
}

fn evaluate_mixed_ts_rust_symbol_ports(ts_has_symbol_port: bool) -> Vec<crate::Outcome> {
    use archkeel_facts::envelope::{LimitSupport, ProfileLimits};
    let mut root = node("sys");
    root["rules"] = json!([rule("REQUIRES", "complete_requires", json!({}))]);
    let (mut rs_a, mut rs_b, mut ts_a, mut ts_b) =
        (node("rs_a"), node("rs_b"), node("ts_a"), node("ts_b"));
    rs_a["requires"] = json!([{"component": "rs_b", "rationale": "r", "through": ["public.op"]}]);
    rs_b["provides"] =
        json!([{"id": "public", "operations": [{"name": "op", "binding": "native.rs_b:op"}]}]);
    if ts_has_symbol_port {
        ts_a["requires"] =
            json!([{"component": "ts_b", "rationale": "r", "through": ["public.fn"]}]);
        ts_b["provides"] =
            json!([{"id": "public", "operations": [{"name": "fn", "binding": "tsapp.b:fn"}]}]);
    }
    let root_bytes = root.to_string().into_bytes();
    let contract = tree(&[
        ("", root),
        ("rs/a", rs_a),
        ("rs/b", rs_b),
        ("ts/a", ts_a),
        ("ts/b", ts_b),
    ])
    .expect("tree")
    .comparison()
    .clone();
    let derive = |reply, ns: &str, profile: Profile, dir: &str| {
        let ingested = archkeel_admission::ingest_typed(reply).expect("reply");
        let settings = Settings::new(ns.to_owned(), Some(profile.analysis_capabilities()), vec![])
            .with_roots(vec![dir.to_owned()])
            .with_producer(Producer::Trusted)
            .with_contract_source(CONTRACT_PATH, &root_bytes);
        crate::tests::derive_graph(&ingested, settings).expect("graph")
    };
    let rs_reply = base_reply(
        Profile::Rust,
        "rs",
        &[
            ("FILE-rs-a", "rs/a/lib.rs", "native.rs_a", "native"),
            ("FILE-rs-b", "rs/b/lib.rs", "native.rs_b", "native"),
        ],
    );
    let mut ts_reply = base_reply(
        Profile::TypeScript,
        "ts",
        &[
            ("FILE-ts-a", "ts/a/index.ts", "tsapp.a", "tsapp"),
            ("FILE-ts-b", "ts/b/index.ts", "tsapp.b", "tsapp"),
        ],
    );
    ts_reply
        .facts
        .capabilities
        .resolution_features
        .retain(|f| f != "script-globals-v1");
    for entry in &mut ts_reply.facts.validation.registered {
        entry.features.retain(|f| f != "script-globals-v1");
    }
    ts_reply.facts.profile_limits = Some(ProfileLimits {
        dependency_symbols: LimitSupport::Unsupported,
        interface_boundary: LimitSupport::Supported,
        publication_surface: LimitSupport::Supported,
    });
    let graph = Graph::join(vec![
        derive(rs_reply, "native", Profile::Rust, "rs"),
        derive(ts_reply, "tsapp", Profile::TypeScript, "ts"),
    ])
    .expect("profiles join");
    let model = Model::of_directories(&contract, graph, None)
        .map_err(|r| r.1)
        .expect("model");
    crate::evaluate(&model, None)
}

#[test]
fn ts_unsupported_dependency_symbols_holds_ts_ports_only_never_rust_components() {
    let rust_only = evaluate_mixed_ts_rust_symbol_ports(false);
    assert_eq!(verdict(&rust_only, "REQUIRES"), ("PASS".to_owned(), None));

    let both = evaluate_mixed_ts_rust_symbol_ports(true);
    assert_eq!(verdict(&both, "REQUIRES").0, "UNKNOWN");
    let req = crate::tree_tests::find(&both, "REQUIRES").expect("REQUIRES outcome");
    let holds: Vec<String> = req
        .result()
        .holds()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert!(holds.iter().any(|h| h.contains("ts_a")), "got: {holds:?}");
    assert!(holds.iter().all(|h| !h.contains("rs_a")), "got: {holds:?}");
}

#[test]
fn mixed_shared_prefix_unused_public_keeps_python_fail_on_rust_coverage_gap() {
    let eval_with = |rs_gap: bool| {
        let mut root = node("sys");
        root["rules"] = json!([rule(
            "SHARED-UNUSED",
            "unused_public",
            json!({"source": "shared"})
        )]);
        let mut py_a = node("py_a");
        py_a["provides"] = json!([{
            "id": "pub",
            "operations": [{"name": "widget", "binding": "shared.py:Widget"}]
        }]);
        let rs = node("rs");
        let root_bytes = root.to_string().into_bytes();
        let built = tree(&[("", root), ("py", py_a), ("rs", rs)]).expect("tree");
        let contract = built.comparison().clone();

        let mut py_reply = base_reply(
            Profile::Python,
            "py",
            &[("FILE-py", "py/mod.py", "shared.py", "shared")],
        );
        add_python_class(
            &mut py_reply,
            "SYM-widget",
            "EVD-widget",
            "py/mod.py",
            "shared.py",
            "Widget",
        );
        let mut rs_reply = base_reply(
            Profile::Rust,
            "rs",
            &[("FILE-rs", "rs/lib.rs", "shared.rs", "shared")],
        );
        if rs_gap {
            add_whole_scope_gap(&mut rs_reply, "EVD-rs-gap", "rs/lib.rs", "shared.rs");
        }
        let needs = Needs::from_reasons([Need::UnusedPublic]);
        let py_ingested = archkeel_admission::ingest_typed(py_reply).expect("python reply");
        let py_g = Graph::derive_for(
            &py_ingested,
            Settings::new(
                "shared".to_owned(),
                Some(Profile::Python.analysis_capabilities()),
                vec![],
            )
            .with_roots(vec!["py".to_owned()])
            .with_producer(Producer::Trusted)
            .with_contract_source(CONTRACT_PATH, &root_bytes),
            &needs,
            TrojanHorses::default(),
        )
        .expect("python graph");
        let rs_ingested = archkeel_admission::ingest_typed(rs_reply).expect("rust reply");
        let rs_g = Graph::derive_for(
            &rs_ingested,
            Settings::new(
                "shared".to_owned(),
                Some(Profile::Rust.analysis_capabilities()),
                vec![],
            )
            .with_roots(vec!["rs".to_owned()])
            .with_producer(Producer::Trusted)
            .with_contract_source(CONTRACT_PATH, &root_bytes),
            &needs,
            TrojanHorses::default(),
        )
        .expect("rust graph");
        let model = Model::of_directories(
            &contract,
            Graph::join(vec![py_g, rs_g]).expect("join"),
            None,
        )
        .map_err(|r| r.1)
        .expect("model");
        crate::evaluate(&model, None)
    };
    let clean = eval_with(false);
    let with_rust_gap = eval_with(true);
    let clean_out = crate::tree_tests::find(&clean, "SHARED-UNUSED").expect("clean outcome");
    let gap_out = crate::tree_tests::find(&with_rust_gap, "SHARED-UNUSED").expect("gap outcome");
    assert_eq!(verdict(&clean, "SHARED-UNUSED").0, "FAIL");
    assert_eq!(verdict(&with_rust_gap, "SHARED-UNUSED").0, "FAIL");
    assert_eq!(clean_out.violations(), gap_out.violations());
    assert!(!gap_out.result().holds().is_empty());
}
