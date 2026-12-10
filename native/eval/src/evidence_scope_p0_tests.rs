// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! P0-A and P0-B controls:
//! 1. Unrelated source gaps and runtime windows do not hold independent rules.
//! 2. Relevant gaps (unparsed Rust file, failed `written_doors`, genuine unresolved bindings) DO hold.
//! 3. Proven violations stay FAIL despite additional gaps.
//! 4. Genuinely unresolved dependencies (`UnresolvedBinding`, `UnresolvedOperation`, `NoTypeck`)
//!    cannot become PASS.
//! 5. Valid static doors remain independently decidable.
//! 6. Scoped `layer_order` (`STUDIO-LAYER-ORDER`) ignores cross-part `requires` targets outside
//!    `components` while still holding missing internal layers and failing inverted internal edges.

use archkeel_contract::fixed_runtime_load::FixedRuntimeLoadRule;
use archkeel_contract::testing::{node, tree};
use archkeel_facts::data::{GapData, GapEffect};
use archkeel_facts::door::{Binding, Site, Unavailability, UnresolvedCause, Use};
use archkeel_facts::envelope::Profile;
use archkeel_facts::ids::{EvidenceId, ModuleName};
use archkeel_facts::sections::{GapFact, Section};
use archkeel_facts::type_reach::RefusalCause;
use archkeel_facts::Record;
use archkeel_model::{Graph, Model, Producer, Settings};
use serde_json::{json, Value};

use crate::evidence_scope_tests::{
    add_whole_scope_gap, base_reply, evidence_for, RustOpts, CONTRACT_PATH,
};
use crate::rule_kind_tests::rule;
use crate::tree_tests::verdict;

fn rust_model(
    specs: &[(&str, &str, &str, &str)],
    nodes: &[(&str, Value)],
    mutate: impl FnOnce(&mut archkeel_facts::envelope::Reply),
) -> Model {
    let root_bytes = nodes[0].1.to_string().into_bytes();
    let built = tree(nodes).expect("tree");
    let mut reply = base_reply(Profile::Rust, "rs", specs);
    mutate(&mut reply);
    let ingested = archkeel_store::ingest_typed(reply).expect("rust reply ingests");
    let settings = Settings::new(
        "native".to_owned(),
        Profile::Rust.as_str().to_owned(),
        Vec::new(),
    )
    .with_roots(vec!["rs".to_owned()])
    .with_producer(Producer::Trusted)
    .with_contract_source(CONTRACT_PATH, &root_bytes);
    let graph = crate::tests::derive_graph(&ingested, settings).expect("rust graph");
    Model::of_directories(built.comparison(), graph, None)
        .map_err(|r| r.1)
        .expect("model")
}

fn add_syn_pair_gap(reply: &mut archkeel_facts::envelope::Reply, source: &str, target: &str) {
    reply
        .facts
        .evidence
        .push(evidence_for("EVD-rs-pair", "rs/a/lib.rs"));
    let mut data = GapData::at("The derive macro Serialize can add code", target);
    data.source_module = Some(ModuleName::new(source));
    let mut record = Record::<GapFact>::unknown_gap(
        "The derive macro Serialize can add code",
        Some("EVD-rs-pair"),
        target,
        GapFact::CollectionGap(data),
    )
    .1;
    record.evidence_ids.push(EvidenceId::new("EVD-rs-pair"));
    reply.facts.coverage.gaps.push(record.clone());
    reply.facts.coverage.full_scope = false;
    for section in &mut reply.facts.sections {
        if let Section::Unknowns(records) = section {
            records.push(record);
            break;
        }
    }
}

fn add_unresolved_site(
    reply: &mut archkeel_facts::envelope::Reply,
    evd: &str,
    source: &str,
    cause: UnresolvedCause,
) {
    reply.facts.evidence.push(evidence_for(evd, "rs/a/lib.rs"));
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

fn add_external_site(
    reply: &mut archkeel_facts::envelope::Reply,
    source: &str,
    path: &str,
    evidence: &str,
) {
    reply.facts.evidence.push(evidence_for(evidence, path));
    reply.facts.written_sites.as_mut().unwrap().configurations[0]
        .sites
        .push(Site {
            source: source.into(),
            target_kind: None,
            other_crate: true,
            evidence: evidence.into(),
            identity: None,
            used: Use::External {
                krate: "ext_pkg".into(),
                identity: "CRATE-ext_pkg".into(),
                macro_path: None,
            },
        });
}

fn p0a_rules() -> Vec<Value> {
    vec![
        rule("ASSIGN", "complete_assignment", json!({"source": "native"})),
        rule(
            "EXT-COMPLETE",
            "complete_external_scope",
            json!({"source": "native"}),
        ),
        rule(
            "EXT-PKG",
            "external_dependency_scope",
            json!({"dependency": "ext_pkg", "allowed_sources": ["native.crate_a"]}),
        ),
        rule(
            "MOD-CYCLES",
            "no_component_cycles",
            json!({"level": "module"}),
        ),
        rule(
            "NO-B-TO-A",
            "forbidden_dependency",
            json!({"source": "native.crate_b", "target": "native.crate_a", "include_type_checking": true}),
        ),
        rule("REQUIRES", "complete_requires", json!({})),
        rule("INTERFACE", "interface_boundary", json!({})),
    ]
}

fn p0a_nodes() -> [(&'static str, Value); 3] {
    let mut root = node("sys");
    root["rules"] = json!(p0a_rules());
    let mut a = node("a");
    a["provides"] =
        json!([{"id": "api", "operations": [{"name": "op", "binding": "native.crate_a:op"}]}]);
    let mut b = node("b");
    b["requires"] = json!([{"component": "a", "rationale": "r", "through": ["api.op"]}]);
    [("", root), ("rs/a", a), ("rs/b", b)]
}

fn eval_fixed(model: &Model) -> (Vec<crate::Outcome>, crate::Conformity) {
    let fixed = FixedRuntimeLoadRule::Standalone;
    let res = crate::evaluate_verification(crate::VerificationRequest {
        model: Ok(model),
        tree_hold: None,
        test_scope: None,
        uml: None,
        fixed: Some(&fixed),
    });
    let (_, fixed_out) = res.builtins.expect("builtins");
    (crate::evaluate(model, None), fixed_out.result.conformity())
}

#[test]
fn written_inventory_does_not_erase_a_scoped_gap() {
    let nodes = p0a_nodes();
    let specs = [
        ("FILE-a", "rs/a/lib.rs", "native.crate_a", "native"),
        ("FILE-b", "rs/b/lib.rs", "native.crate_b", "native"),
    ];
    let model = rust_model(&specs, &nodes, |reply| {
        reply
            .facts
            .evidence
            .push(evidence_for("EVD-scoped", "rs/a/lib.rs"));
        let mut data = GapData::at("unread module", "native.crate_a");
        data.effect = Some(GapEffect::Modules {
            modules: vec![ModuleName::new("native.crate_a")],
        });
        let record = Record::<GapFact>::unknown_gap(
            "unread module",
            Some("EVD-scoped"),
            "native.crate_a",
            GapFact::CollectionGap(data),
        )
        .1;
        reply.facts.coverage.gaps.push(record.clone());
        reply.facts.coverage.full_scope = false;
        for section in &mut reply.facts.sections {
            if let Section::Unknowns(records) = section {
                records.push(record);
                break;
            }
        }
    });
    let (out, _) = eval_fixed(&model);
    assert_eq!(verdict(&out, "REQUIRES").0, "UNKNOWN");
    assert_eq!(verdict(&out, "INTERFACE").0, "UNKNOWN");
    assert_eq!(verdict(&out, "ASSIGN").0, "PASS");
}

#[test]
fn complete_sites_and_closure_gaps_allow_static_doors_and_edges() {
    let nodes = p0a_nodes();
    let specs = [
        ("FILE-a", "rs/a/lib.rs", "native.crate_a", "native"),
        ("FILE-b", "rs/b/lib.rs", "native.crate_b", "native"),
    ];
    let model = rust_model(&specs, &nodes, |reply| {
        add_unresolved_site(
            reply,
            "EVD-unres-cc",
            "native.crate_b",
            UnresolvedCause::ClosureCall,
        );
        add_external_site(reply, "native.crate_a", "rs/a/lib.rs", "EVD-ext");
        reply
            .facts
            .evidence
            .push(evidence_for("EVD-door", "rs/b/lib.rs"));
        let cfg = &mut reply.facts.written_sites.as_mut().unwrap().configurations[0];
        cfg.bindings.push(Binding {
            module: "native.crate_a".into(),
            name: "op".into(),
            identity: "native.crate_a::op".into(),
            exposed: true,
        });
        cfg.sites.push(Site {
            source: "native.crate_b".into(),
            target_kind: None,
            other_crate: true,
            evidence: "EVD-door".into(),
            identity: None,
            used: Use::Entry {
                module: "native.crate_a".into(),
                name: Some("op".into()),
                identity: "native.crate_a::op".into(),
                prefix: false,
                origin: None,
            },
        });
    });
    let (outcomes, fixed) = eval_fixed(&model);
    assert_eq!(fixed, crate::Conformity::Pass);
    for id in ["ASSIGN", "EXT-COMPLETE", "EXT-PKG", "MOD-CYCLES"] {
        assert_eq!(verdict(&outcomes, id), ("PASS".to_owned(), None), "{id}");
    }
    assert_eq!(verdict(&outcomes, "NO-B-TO-A").0, "FAIL");

    // A proven static door remains independently decidable.
    let doors_model = rust_model(&specs, &nodes, |reply| {
        reply
            .facts
            .evidence
            .push(evidence_for("EVD-door-5", "rs/b/lib.rs"));
        let cfg = &mut reply.facts.written_sites.as_mut().unwrap().configurations[0];
        cfg.bindings.push(Binding {
            module: "native.crate_a".into(),
            name: "op".into(),
            identity: "native.crate_a::op".into(),
            exposed: true,
        });
        cfg.sites.push(Site {
            source: "native.crate_b".into(),
            target_kind: None,
            other_crate: true,
            evidence: "EVD-door-5".into(),
            identity: None,
            used: Use::Entry {
                module: "native.crate_a".into(),
                name: Some("op".into()),
                identity: "native.crate_a::op".into(),
                prefix: false,
                origin: None,
            },
        });
    });
    let (doors_out, _) = eval_fixed(&doors_model);
    assert_eq!(verdict(&doors_out, "REQUIRES"), ("PASS".to_owned(), None));
    assert_eq!(verdict(&doors_out, "INTERFACE"), ("PASS".to_owned(), None));
}

#[test]
fn unread_pair_holds_its_readers_without_holding_an_unrelated_source() {
    let nodes = p0a_nodes();
    let specs = [
        ("FILE-a", "rs/a/lib.rs", "native.crate_a", "native"),
        ("FILE-b", "rs/b/lib.rs", "native.crate_b", "native"),
    ];
    for (unread, expected) in [(true, "UNKNOWN"), (false, "PASS")] {
        let model = rust_model(&specs, &nodes, |reply| {
            if unread {
                add_syn_pair_gap(reply, "native.crate_a", "");
            }
        });
        let (out, _) = eval_fixed(&model);
        assert_eq!(verdict(&out, "EXT-COMPLETE").0, expected);
        assert_eq!(verdict(&out, "NO-B-TO-A").0, "PASS");
    }
}

#[test]
fn whole_scope_gap_holds_every_affected_rule() {
    let nodes = p0a_nodes();
    let specs = [
        ("FILE-a", "rs/a/lib.rs", "native.crate_a", "native"),
        ("FILE-b", "rs/b/lib.rs", "native.crate_b", "native"),
    ];
    let whole = rust_model(&specs, &nodes, |reply| {
        add_whole_scope_gap(reply, "EVD-gap", "rs/a/lib.rs", "native.crate_a");
    });
    let (whole_out, _) = eval_fixed(&whole);
    for id in [
        "ASSIGN",
        "EXT-COMPLETE",
        "EXT-PKG",
        "MOD-CYCLES",
        "REQUIRES",
        "INTERFACE",
    ] {
        assert_eq!(verdict(&whole_out, id).0, "UNKNOWN", "{id}");
    }
}

#[test]
fn generic_callback_holds_only_relevant_dependency_rules() {
    let mut nodes = p0a_nodes();
    nodes[0].1["rules"].as_array_mut().unwrap().push(rule(
        "NO-A-TO-B",
        "forbidden_dependency",
        json!({"source": "native.crate_a", "target": "native.crate_b", "include_type_checking": true}),
    ));
    let specs = [
        ("FILE-a", "rs/a/lib.rs", "native.crate_a", "native"),
        ("FILE-b", "rs/b/lib.rs", "native.crate_b", "native"),
    ];
    let model = rust_model(&specs, &nodes, |reply| {
        add_unresolved_site(
            reply,
            "EVD-call",
            "native.crate_a",
            UnresolvedCause::GenericOrVirtual,
        );
        add_external_site(reply, "native.crate_a", "rs/a/lib.rs", "EVD-ext-control");
    });
    let (out, _) = eval_fixed(&model);
    for id in ["NO-A-TO-B", "MOD-CYCLES"] {
        assert_eq!(verdict(&out, id).0, "UNKNOWN", "{id}");
    }
    for id in ["NO-B-TO-A", "ASSIGN", "EXT-COMPLETE", "EXT-PKG"] {
        assert_eq!(verdict(&out, id).0, "PASS", "{id}");
    }
}

#[test]
fn p0a_controls_2_3_and_4_relevant_gaps_unresolved_bindings_and_fail_dominance() {
    let nodes = p0a_nodes();
    let specs = [
        ("FILE-a", "rs/a/lib.rs", "native.crate_a", "native"),
        ("FILE-b", "rs/b/lib.rs", "native.crate_b", "native"),
    ];

    // Control 2a: unparsed Rust file (`!inventory_complete()`) holds layout and edge rules UNKNOWN.
    let unparsed = rust_model(&specs, &nodes, |reply| {
        reply.facts.inputs.push(archkeel_facts::envelope::Input {
            path: "rs/c.rs".into(),
            role: archkeel_facts::envelope::Role::Selected,
            digest: "1".repeat(64),
        });
        reply.facts.coverage.selected_files.push("rs/c.rs".into());
        add_whole_scope_gap(reply, "EVD-unparsed", "rs/c.rs", "native.crate_c");
    });
    let (u_out, u_fixed) = eval_fixed(&unparsed);
    assert_eq!(u_fixed, crate::Conformity::Unknown);
    for id in ["ASSIGN", "EXT-COMPLETE", "MOD-CYCLES", "NO-B-TO-A"] {
        assert_eq!(verdict(&u_out, id).0, "UNKNOWN", "{id}");
    }

    // Control 2b: failed compiler written_doors (`complete: false`) with syn gap holds all UNKNOWN.
    let failed_doors = rust_model(&specs, &nodes, |reply| {
        add_whole_scope_gap(reply, "EVD-gap", "rs/a/lib.rs", "native.crate_a");
        let doors = reply.facts.written_sites.as_mut().unwrap();
        doors.complete = false;
        doors.unavailable = Some(Unavailability::Failed {
            cause: RefusalCause::FactsUnreadable,
        });
    });
    let (f_out, f_fixed) = eval_fixed(&failed_doors);
    assert_eq!(f_fixed, crate::Conformity::Unknown);
    for id in ["ASSIGN", "EXT-COMPLETE", "MOD-CYCLES", "NO-B-TO-A"] {
        assert_eq!(verdict(&f_out, id).0, "UNKNOWN", "{id}");
    }

    // Control 4: genuinely unresolved dependency causes NEVER become PASS.
    for cause in [
        UnresolvedCause::UnresolvedBinding,
        UnresolvedCause::UnresolvedOperation,
        UnresolvedCause::NoTypeck,
    ] {
        let m = rust_model(&specs, &nodes, |reply| {
            add_unresolved_site(reply, "EVD-unres-c4", "native.crate_b", cause);
        });
        let (out, _) = eval_fixed(&m);
        for id in ["EXT-COMPLETE", "EXT-PKG", "MOD-CYCLES", "NO-B-TO-A"] {
            assert_eq!(verdict(&out, id).0, "UNKNOWN", "{cause:?} / {id}");
        }
        // Layout assignment rule remains independently PASS when inventory is complete.
        assert_eq!(verdict(&out, "ASSIGN"), ("PASS".to_owned(), None));
    }

    // Control 3: proven unauthorized external dependency + forbidden edge stay FAIL despite unresolved bindings & gaps.
    let fail_with_gaps = rust_model(&specs, &nodes, |reply| {
        add_whole_scope_gap(reply, "EVD-gap", "rs/a/lib.rs", "native.crate_a");
        add_unresolved_site(
            reply,
            "EVD-unres-c3",
            "native.crate_a",
            UnresolvedCause::UnresolvedBinding,
        );
        add_external_site(reply, "native.crate_b", "rs/b/lib.rs", "EVD-bad-ext");
    });
    let (fail_out, _) = eval_fixed(&fail_with_gaps);
    assert_eq!(verdict(&fail_out, "EXT-PKG").0, "FAIL");
    let _ = (GapEffect::EveryModule, RustOpts::default(), Graph::join);
}

#[test]
fn scoped_layer_order_ignores_external_requires_but_checks_internal_gaps_and_direction() {
    let run_layers = |api_layer: Option<&str>, shell_layer: Option<&str>, bad_internal: bool| {
        let mut root = node("sys");
        root["rules"] = json!([{
            "id": "STUDIO-LAYER-ORDER",
            "kind": "layer_order",
            "rationale": "Studio layers flow inward.",
            "provenance": ["studio/architecture.md"],
            "decided_by": "architect",
            "layers": ["model", "api"],
            "components": ["model", "api"]
        }]);
        let mut model_c = node("model");
        model_c["layer"] = json!("model");
        model_c["provides"] =
            json!([{"id": "pub", "operations": [{"name": "op", "binding": "native.model:op"}]}]);
        if bad_internal {
            model_c["requires"] =
                json!([{"component": "api", "rationale": "inverted", "through": ["pub.op"]}]);
        }
        let mut api_c = node("api");
        api_c["provides"] =
            json!([{"id": "pub", "operations": [{"name": "op", "binding": "native.api:op"}]}]);
        if let Some(layer) = api_layer {
            api_c["layer"] = json!(layer);
        }
        api_c["requires"] = json!([
            {"component": "model", "rationale": "internal", "through": ["pub.op"]},
            {"component": "shell", "rationale": "cross-part", "through": ["pub.op"]}
        ]);
        let mut shell_c = node("shell");
        shell_c["provides"] =
            json!([{"id": "pub", "operations": [{"name": "op", "binding": "native.shell:op"}]}]);
        if let Some(layer) = shell_layer {
            shell_c["layer"] = json!(layer);
        }
        let m = rust_model(
            &[("FILE-a", "rs/a/lib.rs", "native.crate_a", "native")],
            &[
                ("", root),
                ("rs/model", model_c),
                ("rs/api", api_c),
                ("rs/shell", shell_c),
            ],
            |_| {},
        );
        verdict(&crate::evaluate(&m, None), "STUDIO-LAYER-ORDER")
    };

    // Positive control: cross-part `shell` without a layer (or with a foreign layer) passes.
    assert_eq!(
        run_layers(Some("api"), None, false),
        ("PASS".to_owned(), None)
    );
    assert_eq!(
        run_layers(Some("api"), Some("foreign"), false),
        ("PASS".to_owned(), None)
    );
    // Negative control 1: scoped internal component missing its layer holds LayerMetadata UNKNOWN.
    let (missing_verdict, missing_why) = run_layers(None, None, false);
    assert_eq!(missing_verdict, "UNKNOWN");
    assert!(
        missing_why
            .as_ref()
            .is_some_and(|w| w.to_string().contains("no layer of its order")),
        "{missing_why:?}"
    );
    // Negative control 2: inverted internal layer dependency FAILS.
    assert_eq!(run_layers(Some("api"), None, true).0, "FAIL");
}
