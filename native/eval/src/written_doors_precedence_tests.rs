// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Positive and negative controls for AD-2406 `written_doors` precedence over legacy syntax gaps
//! and AD-924 execution-only filtering on `source_symbol_only` rules.

use archkeel_contract::fixed_runtime_load::FixedRuntimeLoadRule;
use archkeel_contract::testing::{node, tree};
use archkeel_facts::data::GapData;
use archkeel_facts::door::{Binding, Site, Unavailability, UnresolvedCause, Use, WrittenSites};
use archkeel_facts::envelope::Profile;
use archkeel_facts::record::Record;
use archkeel_facts::sections::{GapFact, Section};
use archkeel_model::{Graph, ModelTree, Producer, Settings};
use serde_json::{json, Value};

use crate::evidence_scope_tests::{add_whole_scope_gap, base_reply, evidence_for, CONTRACT_PATH};
use crate::rule_kind_tests::rule;
use crate::tree_tests::verdict;

fn add_targetless_pair_gap(
    reply: &mut archkeel_facts::envelope::Reply,
    evd: &str,
    path: &str,
    source: &str,
) {
    reply.facts.coverage.full_scope = false;
    reply.facts.evidence.push(evidence_for(evd, path));
    let mut data = GapData::at("The derive macro Serialize can add code", "");
    data.source_module = Some(archkeel_facts::ids::ModuleName::new(source));
    let (_, record) = Record::<GapFact>::unknown_gap(
        "The derive macro Serialize can add code",
        Some(evd),
        source,
        GapFact::CollectionGap(data),
    );
    reply.facts.coverage.gaps.push(record.clone());
    for section in &mut reply.facts.sections {
        if let Section::Unknowns(records) = section {
            records.push(record);
            break;
        }
    }
}

fn build_mixed_model(
    rules: Vec<Value>,
    mutate_py: impl FnOnce(&mut archkeel_facts::envelope::Reply),
    mutate_rs: impl FnOnce(&mut archkeel_facts::envelope::Reply),
) -> ModelTree {
    let mut root = node("sys");
    root["rules"] = json!(rules);
    let root_bytes = root.to_string().into_bytes();
    let built = tree(&[("", root), ("py", node("py")), ("rs", node("rs"))]).expect("tree");

    let mut py_reply = base_reply(
        Profile::Python,
        "py",
        &[("FILE-py-a", "py/a.py", "pyapp.a", "pyapp")],
    );
    mutate_py(&mut py_reply);
    let py_g = Graph::derive(
        &archkeel_store::ingest_typed(py_reply).expect("py reply"),
        Settings::new(
            "pyapp".to_owned(),
            Profile::Python.as_str().to_owned(),
            Vec::new(),
        )
        .with_roots(vec!["py".to_owned()])
        .with_producer(Producer::Trusted)
        .with_contract_source(CONTRACT_PATH, &root_bytes),
    )
    .expect("py graph");

    let mut rs_reply = base_reply(
        Profile::Rust,
        "rs",
        &[
            ("FILE-rs-a", "rs/a.rs", "native.crate_a", "native"),
            ("FILE-rs-b", "rs/b.rs", "native.crate_b", "native"),
        ],
    );
    mutate_rs(&mut rs_reply);
    let rs_g = Graph::derive(
        &archkeel_store::ingest_typed(rs_reply).expect("rs reply"),
        Settings::new(
            "native".to_owned(),
            Profile::Rust.as_str().to_owned(),
            Vec::new(),
        )
        .with_roots(vec!["rs".to_owned()])
        .with_producer(Producer::Trusted)
        .with_contract_source(CONTRACT_PATH, &root_bytes),
    )
    .expect("rs graph");

    let joined = Graph::join(vec![py_g, rs_g]).expect("join");
    ModelTree::of_directories(built.comparison(), joined, None)
        .map_err(|r| r.1)
        .expect("model tree")
}

fn push_unresolved_site(
    reply: &mut archkeel_facts::envelope::Reply,
    evd: &str,
    source: &str,
    cause: UnresolvedCause,
) {
    reply.facts.evidence.push(evidence_for(evd, "rs/a.rs"));
    if let Some(written) = &mut reply.facts.written_sites {
        written.configurations[0].sites.push(Site {
            source: source.to_owned(),
            target_kind: None,
            other_crate: false,
            evidence: evd.to_owned(),
            identity: None,
            used: Use::Unresolved(cause),
        });
    }
}

fn mixed_rules() -> Vec<Value> {
    vec![
        rule(
            "NATIVE-ASSIGN",
            "complete_assignment",
            json!({"source": "native"}),
        ),
        rule(
            "NATIVE-EXT",
            "complete_external_scope",
            json!({"source": "native"}),
        ),
        rule(
            "NATIVE-NO-B",
            "forbidden_dependency",
            json!({"source": "native.crate_a", "target": "native.crate_b", "include_type_checking": true}),
        ),
        rule("CYCLES", "no_component_cycles", json!({})),
        rule(
            "PY-ASSIGN",
            "complete_assignment",
            json!({"source": "pyapp"}),
        ),
    ]
}

fn verify_tree(tree: &ModelTree) -> crate::RunRows<'_> {
    crate::evaluate_verification(
        Ok(tree),
        None,
        None,
        None,
        Some(&FixedRuntimeLoadRule::Standalone),
    )
}

#[test]
fn complete_written_doors_supersede_legacy_syn_gaps_across_rules_and_builtin_runtime_load() {
    let tree = build_mixed_model(
        mixed_rules(),
        |_| {},
        |rs| {
            add_whole_scope_gap(rs, "EVD-rs-macro", "rs/a.rs", "native.crate_a");
            add_targetless_pair_gap(rs, "EVD-rs-derive", "rs/a.rs", "native.crate_a");
        },
    );
    let eval = verify_tree(&tree);
    let outcomes = &eval.rules[0].1;
    for id in [
        "NATIVE-ASSIGN",
        "NATIVE-EXT",
        "NATIVE-NO-B",
        "CYCLES",
        "PY-ASSIGN",
    ] {
        assert_eq!(verdict(outcomes, id), ("PASS".to_owned(), None), "{id}");
    }
    assert_eq!(
        eval.builtins.as_ref().unwrap().1.result.conformity(),
        crate::Conformity::Pass
    );
}

#[test]
fn unbuilt_cfg_or_missing_written_doors_still_hold_layout_and_builtin_runtime_load_unknown() {
    let cfg_gap = build_mixed_model(
        mixed_rules(),
        |_| {},
        |rs| {
            add_whole_scope_gap(rs, "EVD-rs-macro", "rs/a.rs", "native.crate_a");
            push_unresolved_site(
                rs,
                "EVD-cfg",
                "native.crate_a",
                UnresolvedCause::OutsideConfiguration,
            );
        },
    );
    let cfg_eval = verify_tree(&cfg_gap);
    assert_eq!(verdict(&cfg_eval.rules[0].1, "NATIVE-ASSIGN").0, "UNKNOWN");
    assert_eq!(
        verdict(&cfg_eval.rules[0].1, "PY-ASSIGN"),
        ("PASS".to_owned(), None)
    );
    assert_eq!(
        cfg_eval.builtins.as_ref().unwrap().1.result.conformity(),
        crate::Conformity::Unknown
    );

    let no_doors = build_mixed_model(
        mixed_rules(),
        |_| {},
        |rs| {
            rs.facts.written_sites = None;
            add_whole_scope_gap(rs, "EVD-rs-macro", "rs/a.rs", "native.crate_a");
        },
    );
    let no_doors_eval = verify_tree(&no_doors);
    for id in ["NATIVE-ASSIGN", "NATIVE-EXT", "NATIVE-NO-B", "CYCLES"] {
        assert_eq!(verdict(&no_doors_eval.rules[0].1, id).0, "UNKNOWN", "{id}");
    }
    assert_eq!(
        no_doors_eval
            .builtins
            .as_ref()
            .unwrap()
            .1
            .result
            .conformity(),
        crate::Conformity::Unknown
    );
    assert_eq!(
        verdict(&no_doors_eval.rules[0].1, "PY-ASSIGN"),
        ("PASS".to_owned(), None)
    );
}

#[test]
fn relevant_python_gap_holds_python_and_shared_rules_while_clean_rust_rules_pass() {
    let py_gap = build_mixed_model(
        mixed_rules(),
        |py| add_whole_scope_gap(py, "EVD-py-gap", "py/a.py", "pyapp.a"),
        |_| {},
    );
    let py_eval = verify_tree(&py_gap);
    let outcomes = &py_eval.rules[0].1;
    assert_eq!(verdict(outcomes, "PY-ASSIGN").0, "UNKNOWN");
    assert_eq!(verdict(outcomes, "CYCLES").0, "UNKNOWN");
    assert_eq!(
        py_eval.builtins.as_ref().unwrap().1.result.conformity(),
        crate::Conformity::Unknown
    );
    assert_eq!(
        verdict(outcomes, "NATIVE-ASSIGN"),
        ("PASS".to_owned(), None)
    );
    assert_eq!(verdict(outcomes, "NATIVE-EXT"), ("PASS".to_owned(), None));
}

fn profile_rules() -> Vec<Value> {
    vec![
        rule(
            "SOURCE-ONLY",
            "forbidden_dependency",
            json!({
                "source": "native.crate_a",
                "target": "native",
                "target_symbol": "Profile",
                "source_symbol_only": true,
                "include_type_checking": true
            }),
        ),
        rule(
            "FULL-FORBID",
            "forbidden_dependency",
            json!({
                "source": "native.crate_a",
                "target": "native",
                "target_symbol": "Profile",
                "include_type_checking": true
            }),
        ),
    ]
}

fn declare_profile(rs: &mut archkeel_facts::envelope::Reply) {
    let template = crate::tests::reply(|_| {})
        .expect("base")
        .reply()
        .facts
        .sections
        .iter()
        .find_map(|section| match section {
            Section::Symbols(rows) => rows
                .iter()
                .find(|row| matches!(row.data, archkeel_facts::SymbolFact::Class(_)))
                .cloned(),
            _ => None,
        })
        .expect("class template");
    let mut value = serde_json::to_value(&template).unwrap();
    value["id"] = json!("SYM-profile");
    value["title"] = json!("native.crate_b:Profile");
    value["subjects"] = json!(["native.crate_b.Profile"]);
    value["evidence_ids"] = json!(["EVD-FILE-rs-b"]);
    value["data"]["module"] = json!("native.crate_b");
    value["data"]["name"] = json!("Profile");
    value["data"]["qualified_name"] = json!("native.crate_b.Profile");
    let record = serde_json::from_value(value).unwrap();
    for section in &mut rs.facts.sections {
        if let Section::Symbols(rows) = section {
            rows.push(record);
            break;
        }
    }
}

#[test]
fn source_symbol_only_sets_aside_execution_only_written_causes_but_keeps_binding_gaps_and_fails() {
    let exec_only = build_mixed_model(
        profile_rules(),
        |_| {},
        |rs| {
            declare_profile(rs);
            push_unresolved_site(
                rs,
                "EVD-cb",
                "native.crate_a",
                UnresolvedCause::GenericOrVirtual,
            );
        },
    );
    let exec_out = crate::evaluate(exec_only.root(), None);
    assert_eq!(verdict(&exec_out, "SOURCE-ONLY"), ("PASS".to_owned(), None));
    assert_eq!(verdict(&exec_out, "FULL-FORBID").0, "UNKNOWN");

    let binding_gap = build_mixed_model(
        profile_rules(),
        |_| {},
        |rs| {
            declare_profile(rs);
            push_unresolved_site(
                rs,
                "EVD-bind",
                "native.crate_a",
                UnresolvedCause::UnresolvedBinding,
            );
        },
    );
    let bind_out = crate::evaluate(binding_gap.root(), None);
    assert_eq!(verdict(&bind_out, "SOURCE-ONLY").0, "UNKNOWN");
    assert_eq!(verdict(&bind_out, "FULL-FORBID").0, "UNKNOWN");

    let proven_fail = build_mixed_model(
        profile_rules(),
        |_| {},
        |rs| {
            declare_profile(rs);
            push_unresolved_site(
                rs,
                "EVD-bind",
                "native.crate_a",
                UnresolvedCause::UnresolvedBinding,
            );
            rs.facts.evidence.push(evidence_for("EVD-use", "rs/a.rs"));
            if let Some(written) = &mut rs.facts.written_sites {
                let cfg = &mut written.configurations[0];
                cfg.bindings.push(Binding {
                    module: "native.crate_b".into(),
                    name: "Profile".into(),
                    identity: "native.crate_b::Profile".into(),
                    exposed: true,
                });
                cfg.sites.push(Site {
                    source: "native.crate_a".into(),
                    target_kind: None,
                    other_crate: false,
                    evidence: "EVD-use".into(),
                    identity: None,
                    used: Use::Entry {
                        module: "native.crate_b".into(),
                        name: Some("Profile".into()),
                        identity: "native.crate_b::Profile".into(),
                        prefix: false,
                        origin: None,
                    },
                });
            }
        },
    );
    let fail_out = crate::evaluate(proven_fail.root(), None);
    assert_eq!(verdict(&fail_out, "SOURCE-ONLY").0, "FAIL");
    assert_eq!(verdict(&fail_out, "FULL-FORBID").0, "FAIL");
}

#[test]
fn layout_rule_without_configured_compiler_facts_passes_when_clean_and_holds_on_syn_gap() {
    let not_configured = || {
        Some(WrittenSites {
            configurations: Vec::new(),
            complete: false,
            platform_coverage: Vec::new(),
            unavailable: Some(Unavailability::NotConfigured),
        })
    };
    let clean = build_mixed_model(
        vec![rule(
            "NATIVE-ASSIGN",
            "complete_assignment",
            json!({"source": "native"}),
        )],
        |_| {},
        |rs| rs.facts.written_sites = not_configured(),
    );
    let clean_out = crate::evaluate(clean.root(), None);
    assert_eq!(
        verdict(&clean_out, "NATIVE-ASSIGN"),
        ("PASS".to_owned(), None)
    );

    let gapped = build_mixed_model(
        vec![rule(
            "NATIVE-ASSIGN",
            "complete_assignment",
            json!({"source": "native"}),
        )],
        |_| {},
        |rs| {
            rs.facts.written_sites = not_configured();
            add_whole_scope_gap(rs, "EVD-rs-macro", "rs/a.rs", "native.crate_a");
        },
    );
    let gapped_out = crate::evaluate(gapped.root(), None);
    assert_eq!(verdict(&gapped_out, "NATIVE-ASSIGN").0, "UNKNOWN");
}
