// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Multi-language rule-evidence scoping controls:
//! 1. An unrelated Rust evidence gap does not block a fully evidenced Python-only guarantee.
//! 2. A relevant Python evidence gap produces UNKNOWN.
//! 3. A proven violation stays FAIL despite either gap.
//! 4. An unauthorized external dependency outside `allowed_sources` is still detected, and
//!    evidence gaps outside `allowed_sources` still hold the rule UNKNOWN.

use archkeel_contract::testing::{node, tree};
use archkeel_facts::door::{Configuration, Site, UnresolvedCause, Use, WrittenSites};
use archkeel_facts::envelope::{
    Evidence, Input, LimitSupport, Profile, ProfileLimits, Reply, Role, Target,
};
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName, PackageName};
use archkeel_facts::sections::{GapFact, Section};
use archkeel_facts::Record;
use archkeel_model::{Graph, Model, Producer, Settings};
use serde_json::{json, Value};

use crate::rule_kind_tests::rule;
use crate::tree_tests::verdict;

pub(super) const CONTRACT_PATH: &str = ".archkeel.json";

#[derive(Default)]
pub(super) struct PythonOpts {
    pub(super) violation: bool,
    pub(super) ext_from_b: bool,
    pub(super) coverage_gap: bool,
}

#[derive(Default)]
pub(super) struct RustOpts {
    pub(super) unresolved_written: bool,
    pub(super) coverage_gap: bool,
    pub(super) ext_from_rust: bool,
}

/// The written names of a built-in module of Node, the canonical name first, as the TypeScript
/// collector states them.
pub(super) fn node_names(written: &str) -> Vec<String> {
    let bare = written.strip_prefix("node:").unwrap_or(written);
    match bare {
        "buffer" | "events" | "fs" | "fs/promises" | "path" | "punycode" => {
            vec![bare.to_owned(), format!("node:{bare}")]
        }
        "test" if written != bare => vec![written.to_owned()],
        _ => Vec::new(),
    }
}

/// State the names of each import as the linked TypeScript collector does, or none (`names` is
/// `None`): no JSON reply carries them (#3088).
pub(super) fn state_all_names(reply: &mut Reply, names: Option<fn(&str) -> Vec<String>>) {
    for section in &mut reply.facts.sections {
        if let Section::Imports(records) = section {
            for record in records {
                let data = record.import_mut();
                let written = data.specifier.as_deref().unwrap_or_default();
                data.builtin_names = names.map(|names| names(written));
            }
        }
    }
}

/// Set the imported name and the built-in names of the import record `id`.
pub(super) fn state_names(reply: &mut Reply, id: &str, symbol: Option<&str>, names: &[String]) {
    for section in &mut reply.facts.sections {
        let Section::Imports(records) = section else {
            continue;
        };
        for record in records.iter_mut().filter(|r| r.id.as_str() == id) {
            if let archkeel_facts::ImportFact::Import(data) = &mut record.data {
                data.symbol = symbol.map(str::to_owned);
                data.binding = symbol.map(str::to_owned);
                data.symbols_known = true;
                data.builtin_names = Some(names.to_vec());
            }
        }
    }
}

pub(super) fn base_reply(
    profile: Profile,
    root_scope: &str,
    specs: &[(&str, &str, &str, &str)],
) -> Reply {
    let mut reply = crate::tests::reply(|_| {})
        .expect("base reply")
        .reply()
        .clone();
    let template_file = reply.facts.files[0].clone();
    reply.facts.profile = profile;
    reply.facts.adapter.name = profile.as_str().to_owned();
    reply.facts.source.scope = vec![format!("{root_scope}/**")];
    reply.facts.profile_limits = Some(ProfileLimits {
        dependency_symbols: LimitSupport::Supported,
        interface_boundary: LimitSupport::Supported,
        publication_surface: LimitSupport::Supported,
    });
    reply.facts.files.clear();
    reply.facts.inputs.clear();
    reply.facts.evidence.clear();
    reply.facts.imports.clear();
    reply.facts.coverage.gaps.clear();
    reply.facts.coverage.selected_files.clear();
    reply.facts.coverage.full_scope = true;
    for section in &mut reply.facts.sections {
        match section {
            Section::Imports(v) => v.clear(),
            Section::Symbols(v) => v.clear(),
            Section::Calls(v) => v.clear(),
            Section::References(v) => v.clear(),
            Section::Bindings(v) => v.clear(),
            Section::Constructs(v) => v.clear(),
            Section::TypingSignals(v) => v.clear(),
            Section::Unknowns(v) => v.clear(),
        }
    }
    for &(id, path, module, package) in specs {
        let evd_id = format!("EVD-{id}");
        let mut file = template_file.clone();
        file.id = FactId::new(id);
        file.rel_path = path.to_owned();
        file.module = ModuleName::new(module);
        file.package = PackageName::new(package);
        file.evidence_id = EvidenceId::new(&evd_id);
        reply.facts.inputs.push(Input {
            path: path.to_owned(),
            role: Role::Selected,
            digest: "0".repeat(64),
        });
        reply.facts.coverage.selected_files.push(path.to_owned());
        reply.facts.evidence.push(evidence_for(&evd_id, path));
        reply.facts.files.push(file);
    }
    reply.facts.coverage.files_read = reply.facts.files.len() as u64;
    reply.facts.coverage.files_parsed = reply.facts.files.len() as u64;
    reply.facts.written_sites = (profile == Profile::Rust).then(|| WrittenSites {
        configurations: vec![Configuration {
            sites: Vec::new(),
            ..Configuration::default()
        }],
        complete: true,
        platform_coverage: Vec::new(),
        unavailable: None,
    });
    reply
}

pub(super) fn evidence_for(id: &str, path: &str) -> Evidence {
    Evidence {
        id: EvidenceId::new(id),
        file: path.to_owned(),
        line: 1,
        end_line: 1,
        column: 0,
        excerpt: String::new(),
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn add_import(
    reply: &mut Reply,
    id: &str,
    evd: &str,
    path: &str,
    source_module: &str,
    target_module: &str,
    target_package: &str,
    target: Target,
) {
    let base = crate::tests::reply(|_| {}).expect("base reply");
    let mut record = base
        .reply()
        .facts
        .sections
        .iter()
        .find_map(|section| match section {
            Section::Imports(records) => records.first().cloned(),
            _ => None,
        })
        .expect("template import record");
    record.id = FactId::new(id);
    record.title = format!("{source_module} -> {target_module}");
    record.subjects = vec![source_module.to_owned()];
    record.evidence_ids = vec![EvidenceId::new(evd)];
    let data = match &mut record.data {
        archkeel_facts::sections::ImportFact::Import(d)
        | archkeel_facts::sections::ImportFact::Reexport(d)
        | archkeel_facts::sections::ImportFact::ImportType(d)
        | archkeel_facts::sections::ImportFact::ImportEquals(d)
        | archkeel_facts::sections::ImportFact::Require(d)
        | archkeel_facts::sections::ImportFact::DynamicImport(d)
        | archkeel_facts::sections::ImportFact::ScriptGlobal(d)
        | archkeel_facts::sections::ImportFact::MacroBody(d)
        | archkeel_facts::sections::ImportFact::SelectedImpl(d) => d,
    };
    data.source_module = ModuleName::new(source_module);
    data.source_package =
        PackageName::new(source_module.split('.').next().unwrap_or(source_module));
    data.target_module = ModuleName::new(target_module);
    data.target_package = PackageName::new(target_package);
    data.under_type_checking = false;
    data.reexport = false;
    data.builtin_names = Some(node_names(target_module));
    record.data = archkeel_facts::sections::ImportFact::Import(data.clone());
    reply.facts.evidence.push(evidence_for(evd, path));
    reply.facts.imports.push(target);
    for section in &mut reply.facts.sections {
        if let Section::Imports(records) = section {
            records.push(record);
            break;
        }
    }
}

pub(super) fn add_whole_scope_gap(reply: &mut Reply, evd: &str, path: &str, module: &str) {
    reply.facts.coverage.full_scope = false;
    reply.facts.evidence.push(evidence_for(evd, path));
    let (_, record) = Record::<GapFact>::unknown_gap(
        "macro expansion unread",
        Some(evd),
        module,
        GapFact::collection("macro expansion unread", module),
    );
    reply.facts.coverage.gaps.push(record.clone());
    for section in &mut reply.facts.sections {
        if let Section::Unknowns(records) = section {
            records.push(record);
            break;
        }
    }
}

fn python_graph(opts: &PythonOpts, canonical: &[u8]) -> Graph {
    let mut reply = base_reply(
        Profile::Python,
        "py",
        &[
            ("FILE-py-a", "py/a.py", "pyapp.a", "pyapp"),
            ("FILE-py-b", "py/b.py", "pyapp.b", "pyapp"),
        ],
    );
    if opts.violation {
        add_import(
            &mut reply,
            "IMP-py-ab",
            "EVD-py-ab",
            "py/a.py",
            "pyapp.a",
            "pyapp.b",
            "pyapp",
            Target::Local {
                import_id: FactId::new("IMP-py-ab"),
                file: "py/b.py".to_owned(),
                module: ModuleName::new("pyapp.b"),
                runtime_file: None,
                declaration_file: None,
            },
        );
    }
    if opts.ext_from_b {
        add_import(
            &mut reply,
            "IMP-py-ext",
            "EVD-py-ext",
            "py/b.py",
            "pyapp.b",
            "ext_pkg",
            "ext_pkg",
            Target::External {
                import_id: FactId::new("IMP-py-ext"),
                package: PackageName::new("ext_pkg"),
            },
        );
    }
    if opts.coverage_gap {
        add_whole_scope_gap(&mut reply, "EVD-py-gap", "py/a.py", "pyapp.a");
    }
    let ingested = archkeel_admission::ingest_typed(reply).expect("python reply ingests");
    let settings = Settings::new(
        "pyapp".to_owned(),
        Some(Profile::Python.analysis_capabilities()),
        Vec::new(),
    )
    .with_roots(vec!["py".to_owned()])
    .with_producer(Producer::Trusted)
    .with_contract_source(CONTRACT_PATH, canonical);
    crate::tests::derive_graph(&ingested, settings).expect("python graph derives")
}

pub(super) fn rust_graph(opts: &RustOpts, canonical: &[u8]) -> Graph {
    let mut reply = base_reply(
        Profile::Rust,
        "rs",
        &[("FILE-rs-a", "rs/lib.rs", "native.crate_a", "native")],
    );
    if opts.unresolved_written {
        reply
            .facts
            .evidence
            .push(evidence_for("EVD-rs-site", "rs/lib.rs"));
        if let Some(written) = &mut reply.facts.written_sites {
            written.configurations[0].sites.push(Site {
                source: "native.crate_a".to_owned(),
                target_kind: None,
                other_crate: false,
                evidence: "EVD-rs-site".to_owned(),
                identity: None,
                used: Use::Unresolved(UnresolvedCause::UnlocatedSpan),
            });
        }
    }
    if opts.ext_from_rust {
        reply
            .facts
            .evidence
            .push(evidence_for("EVD-rs-ext", "rs/lib.rs"));
        if let Some(written) = &mut reply.facts.written_sites {
            written.configurations[0].sites.push(Site {
                source: "native.crate_a".to_owned(),
                target_kind: None,
                other_crate: true,
                evidence: "EVD-rs-ext".to_owned(),
                identity: None,
                used: Use::External {
                    krate: "ext_pkg".to_owned(),
                    identity: "CRATE-ext_pkg".to_owned(),
                    macro_path: None,
                },
            });
        }
    }
    if opts.coverage_gap {
        add_whole_scope_gap(&mut reply, "EVD-rs-gap", "rs/lib.rs", "native.crate_a");
    }
    let ingested = archkeel_admission::ingest_typed(reply).expect("rust reply ingests");
    let settings = Settings::new(
        "native".to_owned(),
        Some(Profile::Rust.analysis_capabilities()),
        Vec::new(),
    )
    .with_roots(vec!["rs".to_owned()])
    .with_producer(Producer::Trusted)
    .with_contract_source(CONTRACT_PATH, canonical);
    crate::tests::derive_graph(&ingested, settings).expect("rust graph derives")
}

pub(super) fn evaluate_mixed(
    py_opts: &PythonOpts,
    rs_opts: &RustOpts,
    rules: Vec<Value>,
    rs_requires_py: bool,
) -> Vec<crate::Outcome> {
    let mut root = node("sys");
    root["layer"] = json!("app");
    root["rules"] = json!(rules);
    let mut py = node("py");
    py["layer"] = json!("app");
    py["provides"] =
        json!([{"id": "public", "operations": [{"name": "op", "binding": "pyapp.a:op"}]}]);
    let mut rs = node("rs");
    rs["layer"] = json!("core");
    if rs_requires_py {
        rs["requires"] =
            json!([{"component": "py", "rationale": "bad layer edge", "through": ["public.op"]}]);
    }
    let root_bytes = root.to_string().into_bytes();
    let built = tree(&[("", root), ("py", py), ("rs", rs)]).expect("contract tree");
    let contract = built.comparison().clone();
    let py_g = python_graph(py_opts, &root_bytes);
    let rs_g = rust_graph(rs_opts, &root_bytes);
    let graph = Graph::join(vec![py_g, rs_g]).expect("profiles join");
    let model = Model::of_directories(&contract, graph, None)
        .map_err(|refused| refused.1)
        .expect("model derives");
    crate::evaluate(&model, None)
}

fn base_rules() -> Vec<Value> {
    vec![
        rule(
            "PY-ASSIGN",
            "complete_assignment",
            json!({"source": "pyapp"}),
        ),
        rule(
            "PY-NO-CROSS",
            "forbidden_dependency",
            json!({"source": "pyapp.a", "target": "pyapp.b", "include_type_checking": true}),
        ),
        rule(
            "PY-EXT",
            "complete_external_scope",
            json!({"source": "pyapp"}),
        ),
        rule(
            "EXT-SCOPE",
            "external_dependency_scope",
            json!({"dependency": "ext_pkg", "allowed_sources": ["pyapp.a"]}),
        ),
        rule("LAYERS", "layer_order", json!({"layers": ["core", "app"]})),
    ]
}

#[test]
fn control_1_unrelated_rust_gaps_do_not_block_python_only_guarantees_or_layers() {
    let outcomes = evaluate_mixed(
        &PythonOpts::default(),
        &RustOpts {
            unresolved_written: true,
            coverage_gap: true,
            ext_from_rust: false,
        },
        base_rules(),
        false,
    );
    assert_eq!(verdict(&outcomes, "PY-ASSIGN"), ("PASS".to_owned(), None));
    assert_eq!(verdict(&outcomes, "PY-NO-CROSS"), ("PASS".to_owned(), None));
    assert_eq!(verdict(&outcomes, "PY-EXT"), ("PASS".to_owned(), None));
    assert_eq!(verdict(&outcomes, "LAYERS"), ("PASS".to_owned(), None));
    // Whole-system external dependency rule MUST still be UNKNOWN because Rust lies outside allowed_sources.
    assert_eq!(verdict(&outcomes, "EXT-SCOPE").0, "UNKNOWN");
}

#[test]
fn control_2_relevant_python_gap_produces_unknown_for_python_rules() {
    let outcomes = evaluate_mixed(
        &PythonOpts {
            coverage_gap: true,
            ..PythonOpts::default()
        },
        &RustOpts::default(),
        base_rules(),
        false,
    );
    assert_eq!(verdict(&outcomes, "PY-ASSIGN").0, "UNKNOWN");
    assert_eq!(verdict(&outcomes, "PY-NO-CROSS").0, "UNKNOWN");
    assert_eq!(verdict(&outcomes, "PY-EXT").0, "UNKNOWN");
    // Contract-only layer_order still passes despite Python collector gap.
    assert_eq!(verdict(&outcomes, "LAYERS"), ("PASS".to_owned(), None));
}

#[test]
fn control_3_proven_violation_stays_fail_despite_rust_or_python_gaps() {
    let with_rust_gap = evaluate_mixed(
        &PythonOpts {
            violation: true,
            ..PythonOpts::default()
        },
        &RustOpts {
            unresolved_written: true,
            coverage_gap: true,
            ext_from_rust: false,
        },
        base_rules(),
        false,
    );
    assert_eq!(verdict(&with_rust_gap, "PY-NO-CROSS").0, "FAIL");

    let with_py_gap = evaluate_mixed(
        &PythonOpts {
            violation: true,
            coverage_gap: true,
            ext_from_b: false,
        },
        &RustOpts::default(),
        base_rules(),
        false,
    );
    assert_eq!(verdict(&with_py_gap, "PY-NO-CROSS").0, "FAIL");
}

#[test]
fn control_4_unauthorized_external_dependency_outside_allowed_sources_is_detected() {
    let py_outside = evaluate_mixed(
        &PythonOpts {
            ext_from_b: true,
            ..PythonOpts::default()
        },
        &RustOpts::default(),
        base_rules(),
        false,
    );
    assert_eq!(verdict(&py_outside, "EXT-SCOPE").0, "FAIL");

    let mut rules = base_rules();
    rules.push(rule(
        "NATIVE-EXT",
        "complete_external_scope",
        json!({"source": "native"}),
    ));
    let rust_outside = evaluate_mixed(
        &PythonOpts::default(),
        &RustOpts {
            ext_from_rust: true,
            unresolved_written: true,
            coverage_gap: false,
        },
        rules,
        false,
    );
    assert_eq!(verdict(&rust_outside, "NATIVE-EXT").0, "FAIL");
    // Only Cargo uses the name of the Python rule: one hold names the field `ecosystem` (#3070).
    // The fixture also leaves Rust written sites unresolved, so the decision can cite that hold first.
    assert_eq!(verdict(&rust_outside, "EXT-SCOPE").0, "UNKNOWN");
    let holds = crate::tree_tests::find(&rust_outside, "EXT-SCOPE")
        .map(|outcome| outcome.result().holds().to_vec())
        .unwrap_or_default();
    let unnamed = holds.iter().find(|hold| {
        matches!(
            hold,
            archkeel_model::Reason::NotComplete(archkeel_model::Cause::EcosystemUnnamed(_))
        )
    });
    let text = unnamed.map(ToString::to_string).unwrap_or_default();
    assert!(text.contains("set the rule field `ecosystem`"), "{holds:?}");
}

#[test]
fn layer_order_fails_outer_layer_requires_despite_unresolved_rust_written_sites() {
    let outcomes = evaluate_mixed(
        &PythonOpts::default(),
        &RustOpts {
            unresolved_written: true,
            coverage_gap: true,
            ext_from_rust: false,
        },
        base_rules(),
        true,
    );
    assert_eq!(verdict(&outcomes, "LAYERS"), ("FAIL".to_owned(), None));
}
