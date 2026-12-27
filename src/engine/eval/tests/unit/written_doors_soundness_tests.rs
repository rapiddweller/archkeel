// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Soundness controls for `complete_requires` and `interface_boundary` over `written_doors`
//! profiles (single-profile Rust and mixed Python + Rust):
//! - 3A-2 and 3A: unscanned and planned components hold both rules UNKNOWN.
//! - 3C: component claiming a module outside namespace holds both rules UNKNOWN.
//! - 3B-2: mixed clean Python + Rust with Rust coverage/scoped/inventory/worktree/producer gaps
//!   holds both rules UNKNOWN.
//! - Proven violations still stay FAIL (`FAIL > UNKNOWN`) and clean complete fixtures PASS.

use archkeel_contract::testing::{node, tree};
use archkeel_facts::data::{GapData, GapEffect};
use archkeel_facts::door::{Binding, Site, Unavailability, Use};
use archkeel_facts::envelope::Profile;
use archkeel_facts::ids::ModuleName;
use archkeel_facts::sections::{GapFact, Section};
use archkeel_facts::type_reach::RefusalCause;
use archkeel_facts::Record;
use archkeel_model::{Graph, Model, Producer, Settings};
use serde_json::{json, Value};

use crate::evidence_scope_tests::{
    base_reply, evaluate_mixed, evidence_for, rust_graph, PythonOpts, RustOpts, CONTRACT_PATH,
};
use crate::rule_kind_tests::rule;
use crate::tree_tests::verdict;

fn door_rules() -> Vec<Value> {
    vec![
        rule("REQUIRES", "complete_requires", json!({})),
        rule("INTERFACE", "interface_boundary", json!({})),
    ]
}

fn rust_single_graph(
    specs: &[(&str, &str, &str, &str)],
    roots: Vec<String>,
    canonical: &[u8],
    mutate: impl FnOnce(&mut archkeel_facts::envelope::Reply),
    producer: Producer,
) -> Graph {
    let mut reply = base_reply(Profile::Rust, "rs", specs);
    mutate(&mut reply);
    let ingested = archkeel_admission::ingest_typed(reply).expect("rust reply ingests");
    let settings = Settings::new(
        "native".to_owned(),
        Some(Profile::Rust.analysis_capabilities()),
        Vec::new(),
    )
    .with_roots(roots)
    .with_producer(producer)
    .with_contract_source(CONTRACT_PATH, canonical);
    crate::tests::derive_graph(&ingested, settings).expect("rust graph derives")
}

#[test]
fn single_profile_rust_unscanned_component_holds_requires_and_interface_unknown() {
    let mut root = node("sys");
    root["rules"] = json!(door_rules());
    let rs = node("rs");
    let unscanned = node("unscanned");
    let root_bytes = root.to_string().into_bytes();

    // Positive control: every component sits inside `roots`.
    let clean_tree = tree(&[("", root.clone()), ("rs", rs.clone())]).expect("clean tree");
    let clean_graph = rust_single_graph(
        &[("FILE-rs-a", "rs/lib.rs", "native.crate_a", "native")],
        vec!["rs".to_owned()],
        &root_bytes,
        |_| {},
        Producer::Trusted,
    );
    let clean_model = Model::of_directories(clean_tree.comparison(), clean_graph, None)
        .map_err(|r| r.1)
        .expect("clean model");
    let clean_out = crate::evaluate(&clean_model, None);
    assert_eq!(verdict(&clean_out, "REQUIRES"), ("PASS".to_owned(), None));
    assert_eq!(verdict(&clean_out, "INTERFACE"), ("PASS".to_owned(), None));

    // Counter-example 3A-2: component `unscanned` lies outside `roots: ["rs"]`.
    let gap_tree = tree(&[
        ("", root.clone()),
        ("rs", rs.clone()),
        ("unscanned", unscanned.clone()),
    ])
    .expect("unscanned tree");
    let gap_graph = rust_single_graph(
        &[("FILE-rs-a", "rs/lib.rs", "native.crate_a", "native")],
        vec!["rs".to_owned()],
        &root_bytes,
        |_| {},
        Producer::Trusted,
    );
    let gap_model = Model::of_directories(gap_tree.comparison(), gap_graph, None)
        .map_err(|r| r.1)
        .expect("gap model");
    let gap_out = crate::evaluate(&gap_model, None);
    assert_eq!(verdict(&gap_out, "REQUIRES").0, "UNKNOWN");
    assert_eq!(verdict(&gap_out, "INTERFACE").0, "UNKNOWN");

    // FAIL > UNKNOWN: a proven unauthorized Rust crossing stays FAIL even with an unscanned component.
    let rs_a = node("rs_a");
    let rs_b = node("rs_b");
    let fail_tree = tree(&[
        ("", root),
        ("rs/a", rs_a),
        ("rs/b", rs_b),
        ("unscanned", unscanned),
    ])
    .expect("fail tree");
    let fail_graph = rust_single_graph(
        &[
            ("FILE-rs-a", "rs/a/lib.rs", "native.crate_a", "native"),
            ("FILE-rs-b", "rs/b/lib.rs", "native.crate_b", "native"),
        ],
        vec!["rs".to_owned()],
        &root_bytes,
        |reply| {
            reply
                .facts
                .evidence
                .push(evidence_for("EVD-cross", "rs/a/lib.rs"));
            if let Some(written) = &mut reply.facts.written_sites {
                written.configurations[0].sites.push(Site {
                    source: "native.crate_a".to_owned(),
                    target_kind: None,
                    other_crate: true,
                    evidence: "EVD-cross".to_owned(),
                    identity: None,
                    used: Use::Entry {
                        module: "native.crate_b".to_owned(),
                        name: Some("secret".to_owned()),
                        identity: "native.crate_b::secret".to_owned(),
                        prefix: false,
                        origin: None,
                    },
                });
            }
        },
        Producer::Trusted,
    );
    let fail_model = Model::of_directories(fail_tree.comparison(), fail_graph, None)
        .map_err(|r| r.1)
        .expect("fail model");
    let fail_out = crate::evaluate(&fail_model, None);
    assert_eq!(verdict(&fail_out, "REQUIRES").0, "FAIL");
    assert_eq!(verdict(&fail_out, "INTERFACE").0, "FAIL");
}

#[test]
fn single_profile_rust_planned_component_holds_requires_and_interface_unknown() {
    let mut root = node("sys");
    root["rules"] = json!(door_rules());
    let rs = node("rs");
    let mut planned = node("planned");
    planned["lifecycle"] = json!("planned");
    let root_bytes = root.to_string().into_bytes();

    // Counter-example 3A: planned component (both inside and outside roots) must hold UNKNOWN.
    for (path, roots) in [
        ("rs/planned", vec!["rs".to_owned()]),
        ("future", vec!["rs".to_owned()]),
    ] {
        let built = tree(&[
            ("", root.clone()),
            ("rs", rs.clone()),
            (path, planned.clone()),
        ])
        .expect("planned tree");
        let graph = rust_single_graph(
            &[("FILE-rs-a", "rs/lib.rs", "native.crate_a", "native")],
            roots,
            &root_bytes,
            |_| {},
            Producer::Trusted,
        );
        let model = Model::of_directories(built.comparison(), graph, None)
            .map_err(|r| r.1)
            .expect("planned model");
        let out = crate::evaluate(&model, None);
        assert_eq!(verdict(&out, "REQUIRES").0, "UNKNOWN", "path={path}");
        assert_eq!(verdict(&out, "INTERFACE").0, "UNKNOWN", "path={path}");
    }
}

#[test]
fn single_profile_rust_outside_namespace_holds_requires_and_interface_unknown() {
    // Counter-example 3C: component claiming a module outside the namespace holds UNKNOWN.
    let mut root = node("sys");
    root["rules"] = json!(door_rules());
    let mut rs = node("rs");
    rs["modules"] = json!(["other.outside_ns"]);
    let root_bytes = root.to_string().into_bytes();
    let built = tree(&[("", root), ("rs", rs)]).expect("outside ns tree");
    let graph = rust_single_graph(
        &[("FILE-rs-a", "rs/lib.rs", "native.crate_a", "native")],
        vec!["rs".to_owned()],
        &root_bytes,
        |_| {},
        Producer::Trusted,
    );
    let model = Model::of_directories(built.comparison(), graph, None)
        .map_err(|r| r.1)
        .expect("outside ns model");
    let out = crate::evaluate(&model, None);
    assert_eq!(verdict(&out, "REQUIRES").0, "UNKNOWN");
    assert_eq!(verdict(&out, "INTERFACE").0, "UNKNOWN");
}

fn evaluate_mixed_custom_rust(
    mutate_rust: impl FnOnce(&mut archkeel_facts::envelope::Reply),
    producer: Producer,
) -> Vec<crate::Outcome> {
    let mut root = node("sys");
    root["rules"] = json!(door_rules());
    let root_bytes = root.to_string().into_bytes();
    let built = tree(&[("", root), ("py", node("py")), ("rs", node("rs"))]).expect("tree");
    let py_reply = base_reply(
        Profile::Python,
        "py",
        &[("FILE-py-a", "py/a.py", "pyapp.a", "pyapp")],
    );
    let py_ingested = archkeel_admission::ingest_typed(py_reply).expect("py reply");
    let py_settings = Settings::new(
        "pyapp".to_owned(),
        Some(Profile::Python.analysis_capabilities()),
        Vec::new(),
    )
    .with_roots(vec!["py".to_owned()])
    .with_producer(Producer::Trusted)
    .with_contract_source(CONTRACT_PATH, &root_bytes);
    let py_g = crate::tests::derive_graph(&py_ingested, py_settings).expect("py graph");
    let rs_g = rust_single_graph(
        &[("FILE-rs-a", "rs/lib.rs", "native.crate_a", "native")],
        vec!["rs".to_owned()],
        &root_bytes,
        mutate_rust,
        producer,
    );
    let joined = Graph::join(vec![py_g, rs_g]).expect("join");
    let model = Model::of_directories(built.comparison(), joined, None)
        .map_err(|r| r.1)
        .expect("model");
    crate::evaluate(&model, None)
}

#[test]
fn mixed_python_and_rust_coverage_gap_holds_requires_and_interface_unknown() {
    let rules = door_rules();

    // Positive control: clean Python + clean Rust passes both rules.
    let clean = evaluate_mixed(
        &PythonOpts::default(),
        &RustOpts::default(),
        rules.clone(),
        false,
    );
    assert_eq!(verdict(&clean, "REQUIRES"), ("PASS".to_owned(), None));
    assert_eq!(verdict(&clean, "INTERFACE"), ("PASS".to_owned(), None));

    // Counter-example 3B-2: clean Python + Rust incomplete written_doors holds UNKNOWN.
    let rs_gap = evaluate_mixed_custom_rust(
        |reply| {
            reply.facts.written_sites = None;
        },
        Producer::Trusted,
    );
    assert_eq!(verdict(&rs_gap, "REQUIRES").0, "UNKNOWN");
    assert_eq!(verdict(&rs_gap, "INTERFACE").0, "UNKNOWN");

    // The collector did not bound this gap. A complete inventory cannot prove what it covers.
    let syn_only = evaluate_mixed(
        &PythonOpts::default(),
        &RustOpts {
            coverage_gap: true,
            ..RustOpts::default()
        },
        rules.clone(),
        false,
    );
    assert_eq!(verdict(&syn_only, "REQUIRES").0, "UNKNOWN");
    assert_eq!(verdict(&syn_only, "INTERFACE").0, "UNKNOWN");

    // FAIL > UNKNOWN: proven Python violation stays FAIL even with Rust coverage gap.
    let mut root = node("sys");
    root["rules"] = json!(rules);
    let root_bytes = root.to_string().into_bytes();
    let built = tree(&[
        ("", root),
        ("py/a", node("py_a")),
        ("py/b", node("py_b")),
        ("rs", node("rs")),
    ])
    .expect("mixed tree");
    let mut py_reply = base_reply(
        Profile::Python,
        "py",
        &[
            ("FILE-py-a", "py/a/mod.py", "pyapp.a", "pyapp"),
            ("FILE-py-b", "py/b/mod.py", "pyapp.b", "pyapp"),
        ],
    );
    crate::evidence_scope_tests::add_import(
        &mut py_reply,
        "IMP-py-bad",
        "EVD-py-bad",
        "py/a/mod.py",
        "pyapp.a",
        "pyapp.b",
        "pyapp",
        archkeel_facts::envelope::Target::Local {
            import_id: archkeel_facts::ids::FactId::new("IMP-py-bad"),
            file: "py/b/mod.py".to_owned(),
            module: ModuleName::new("pyapp.b"),
            runtime_file: None,
            declaration_file: None,
        },
    );
    let py_ingested = archkeel_admission::ingest_typed(py_reply).expect("py reply");
    let py_settings = Settings::new(
        "pyapp".to_owned(),
        Some(Profile::Python.analysis_capabilities()),
        Vec::new(),
    )
    .with_roots(vec!["py".to_owned()])
    .with_producer(Producer::Trusted)
    .with_contract_source(CONTRACT_PATH, &root_bytes);
    let py_g = crate::tests::derive_graph(&py_ingested, py_settings).expect("py graph");
    let rs_g = rust_graph(
        &RustOpts {
            coverage_gap: true,
            ..RustOpts::default()
        },
        &root_bytes,
    );
    let joined = Graph::join(vec![py_g, rs_g]).expect("join");
    let model = Model::of_directories(built.comparison(), joined, None)
        .map_err(|r| r.1)
        .expect("model");
    let out = crate::evaluate(&model, None);
    assert_eq!(verdict(&out, "REQUIRES").0, "FAIL");
    assert_eq!(verdict(&out, "INTERFACE").0, "FAIL");
}

#[test]
fn mixed_python_and_rust_scoped_inventory_and_state_gaps_hold_unknown() {
    // (a) Python scoped gap still holds REQUIRES/INTERFACE UNKNOWN in mixed Python+Rust systems.
    let py_gap = evaluate_mixed(
        &PythonOpts {
            coverage_gap: true,
            ..PythonOpts::default()
        },
        &RustOpts::default(),
        door_rules(),
        false,
    );
    assert_eq!(verdict(&py_gap, "REQUIRES").0, "UNKNOWN");
    assert_eq!(verdict(&py_gap, "INTERFACE").0, "UNKNOWN");

    // (b) Rust incomplete inventory (unparsed selected file -> files_parsed < selected_files).
    let o_inv = evaluate_mixed_custom_rust(
        |reply| {
            reply.facts.coverage.full_scope = false;
            reply.facts.inputs.push(archkeel_facts::envelope::Input {
                path: "rs/unparsed.rs".to_owned(),
                role: archkeel_facts::envelope::Role::Selected,
                digest: "1".repeat(64),
            });
            reply
                .facts
                .coverage
                .selected_files
                .push("rs/unparsed.rs".to_owned());
            let mut data = GapData::at("parse error", "native.unparsed");
            data.effect = Some(GapEffect::Layout {
                modules: vec![ModuleName::new("native.unparsed")],
            });
            let (_, record) = Record::<GapFact>::unknown_gap(
                "parse error",
                None,
                "native.unparsed",
                GapFact::CollectionGap(data),
            );
            reply.facts.coverage.gaps.push(record.clone());
            for section in &mut reply.facts.sections {
                if let Section::Unknowns(records) = section {
                    records.push(record);
                    break;
                }
            }
        },
        Producer::Trusted,
    );
    assert_eq!(verdict(&o_inv, "REQUIRES").0, "UNKNOWN");
    let req_holds: Vec<String> = crate::tree_tests::find(&o_inv, "REQUIRES")
        .expect("REQUIRES outcome")
        .result()
        .holds()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert!(
        req_holds
            .iter()
            .any(|hold| hold.contains("did not read and parse each selected file")),
        "expected Rust inventory_complete hold, got {req_holds:?}"
    );

    // (c) Rust git_unknown + Producer::External.
    let o_ext = evaluate_mixed_custom_rust(
        |reply| {
            reply.facts.source.git_head = "unknown".to_owned();
        },
        Producer::External,
    );
    assert_eq!(verdict(&o_ext, "REQUIRES").0, "UNKNOWN");
    assert_eq!(verdict(&o_ext, "INTERFACE").0, "UNKNOWN");
}

#[test]
fn eval_permits_auto_granted_type_bindings_and_rejects_ungranted_operations() {
    let (mut root, mut provider, mut consumer) = (node("sys"), node("provider"), node("consumer"));
    root["rules"] = json!(door_rules());
    provider["provides"] = json!([{"id": "api", "operations": [
        {
            "name": "allowed_op",
            "binding": "native.provider:allowed_op",
            "signature": {"parameters": [], "returns": "AllowedType"}
        },
        {"name": "denied_op", "binding": "native.provider:denied_op"}
    ]}]);
    provider["types"] = json!([
        {"kind": "opaque", "name": "AllowedType", "binding": "native.provider:AllowedType"},
        {"kind": "opaque", "name": "UnrelatedType", "binding": "native.provider:UnrelatedType"}
    ]);
    consumer["requires"] = json!([{"component": "provider", "rationale": "Call allowed_op and name its return type.", "through": ["api.allowed_op"]}]);
    let root_bytes = root.to_string().into_bytes();
    let built = tree(&[
        ("", root),
        ("rs/provider", provider),
        ("rs/consumer", consumer),
    ])
    .expect("tree");
    let eval_with = |name: &str| {
        let graph = rust_single_graph(
            &[
                ("FILE-p", "rs/provider/lib.rs", "native.provider", "native"),
                ("FILE-c", "rs/consumer/lib.rs", "native.consumer", "native"),
            ],
            vec!["rs".to_owned()],
            &root_bytes,
            |reply| {
                reply
                    .facts
                    .evidence
                    .push(evidence_for("EVD-cross", "rs/consumer/lib.rs"));
                if let Some(written) = &mut reply.facts.written_sites {
                    let identity = format!("native.provider::{name}");
                    let cfg = &mut written.configurations[0];
                    cfg.bindings.push(Binding {
                        original_identity: None,
                        reexport_definition: None,
                        module: "native.provider".into(),
                        name: name.into(),
                        identity: identity.clone(),
                        exposed: true,
                    });
                    cfg.sites.push(Site {
                        source: "native.consumer".into(),
                        target_kind: None,
                        other_crate: true,
                        evidence: "EVD-cross".into(),
                        identity: None,
                        used: Use::Entry {
                            module: "native.provider".into(),
                            name: Some(name.into()),
                            identity,
                            prefix: false,
                            origin: None,
                        },
                    });
                }
            },
            Producer::Trusted,
        );
        crate::evaluate(
            &Model::of_directories(built.comparison(), graph, None)
                .map_err(|r| r.1)
                .expect("model"),
            None,
        )
    };
    // Positive controls: explicitly granted operation and signature-referenced provider type both PASS.
    assert_eq!(verdict(&eval_with("allowed_op"), "REQUIRES").0, "PASS");
    assert_eq!(verdict(&eval_with("AllowedType"), "REQUIRES").0, "PASS");
    // Negative controls: ungranted operation and unrelated provider type both FAIL REQUIRES (F4).
    assert_eq!(verdict(&eval_with("denied_op"), "REQUIRES").0, "FAIL");
    assert_eq!(verdict(&eval_with("UnrelatedType"), "REQUIRES").0, "FAIL");
}

/// AD-4107: without a compiler build, a direct rule reads the written imports. Each other kind still
/// needs the inventory, and a build that read only a part of the code keeps every hold.
#[test]
fn a_direct_rule_over_modules_needs_no_compiler_build() {
    let direct = json!({
        "source": "native.crate_a", "target": "native.crate_b", "include_type_checking": true
    });
    let with = |key: &str, value: Value| {
        let mut fields = direct.clone();
        fields[key] = value;
        fields
    };
    let forbidden = |id, fields| rule(id, "forbidden_dependency", fields);
    let mut root = node("sys");
    root["rules"] = json!([
        forbidden("DIRECT", direct.clone()),
        forbidden("INDIRECT", with("indirect", json!(true))),
        forbidden("SYMBOL", with("target_symbol", json!("secret"))),
        rule(
            "SIBLINGS",
            "sibling_isolation",
            json!({"members": ["native.crate_a", "native.crate_b"]})
        ),
        rule("CYCLES", "no_component_cycles", json!({})),
        rule("REQUIRES", "complete_requires", json!({})),
        rule("INTERFACE", "interface_boundary", json!({})),
    ]);
    let bytes = root.to_string().into_bytes();
    let verdicts = |built: bool| {
        let nodes = tree(&[("", root.clone()), ("rs", node("rs"))]).expect("tree");
        let graph = rust_single_graph(
            &[
                ("FILE-rs-a", "rs/a/lib.rs", "native.crate_a", "native"),
                ("FILE-rs-b", "rs/b/lib.rs", "native.crate_b", "native"),
            ],
            vec!["rs".to_owned()],
            &bytes,
            |reply| {
                let doors = reply.facts.written_sites.as_mut().expect("written sites");
                doors.complete = false;
                if !built {
                    doors.configurations.clear();
                    doors.unavailable = Some(Unavailability::Failed {
                        cause: RefusalCause::OperatorNotAllowed,
                    });
                }
            },
            Producer::Trusted,
        );
        let model = Model::of_directories(nodes.comparison(), graph, None)
            .map_err(|r| r.1)
            .expect("model");
        let out = crate::evaluate(&model, None);
        let ids = [
            "DIRECT",
            "INDIRECT",
            "SYMBOL",
            "SIBLINGS",
            "CYCLES",
            "REQUIRES",
            "INTERFACE",
        ];
        ids.map(|id| verdict(&out, id).0)
    };
    let mut expected = ["UNKNOWN"; 7];
    assert_eq!(verdicts(true), expected);
    expected[0] = "PASS";
    assert_eq!(verdicts(false), expected);
}
