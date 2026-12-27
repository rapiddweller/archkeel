// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Controls for `#2532 P0-1`: re-exported bindings and `Grant.uses` member identity across
//! Python and TypeScript:
//! 1. Granted re-export + `uses` member resolves to defining submodule -> `PASS`.
//! 2. Ungranted private `Memstore` or ungranted member -> `FAIL`.
//! 3. Ambiguous re-export alias stays `UNKNOWN` (never `PASS`, never false `FAIL`).

use archkeel_contract::testing::{node, tree};
use archkeel_facts::data::{CallableData, ClassData, Declared, ReferenceData};
use archkeel_facts::envelope::{Profile, Target};
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName, PackageName};
use archkeel_facts::nested::{MemberInventory, VisibilityDetail};
use archkeel_facts::sections::{ImportFact, Section};
use archkeel_facts::vocab::{
    Area, ClassKind, EvidenceClass, InventoryStatus, MemberKind, MethodKind, Status,
    Use as VocabUse,
};
use archkeel_facts::{Record, ReferenceFact, SymbolFact};
use archkeel_model::{Graph, Model, Need, Needs, Producer, Settings, TrojanHorses};
use serde_json::{json, Value};

use crate::evidence_scope_tests::{add_import, base_reply, evidence_for, CONTRACT_PATH};
use crate::rule_kind_tests::rule;
use crate::tree_tests::verdict;

pub(super) fn lang_vis(name: &str) -> VisibilityDetail {
    VisibilityDetail {
        basis: "language".to_owned(),
        kind: "language".to_owned(),
        spelling: name.to_owned(),
    }
}

fn fn_or_method_rec(
    module: &str,
    evd: &str,
    parent_id: Option<&str>,
    name: &str,
    qualified: &str,
) -> Record<SymbolFact> {
    let mut data = CallableData::declared(
        Declared {
            module: ModuleName::new(module),
            package: PackageName::new("app"),
            name: name.to_owned(),
            qualified_name: qualified.to_owned(),
            parent: parent_id.map(str::to_owned),
            lexical_parent_id: parent_id.map(FactId::new),
            unique: true,
            visibility: lang_vis(name),
        },
        parent_id.map(|_| MethodKind::Instance),
    );
    data.signature_complete = Some(true);
    let sym = if parent_id.is_some() {
        SymbolFact::Method(data)
    } else {
        SymbolFact::Function(data)
    };
    Record {
        id: FactId::new(format!("SYM-{qualified}")),
        evidence_class: EvidenceClass::Fact,
        area: Area::Source,
        title: qualified.to_owned(),
        subjects: vec![qualified.to_owned()],
        evidence_ids: vec![EvidenceId::new(evd)],
        fact_ids: Vec::new(),
        data: sym,
    }
}

fn class_with_methods(
    module: &str,
    evd: &str,
    cls_name: &str,
    methods: &[&str],
) -> Vec<Record<SymbolFact>> {
    let cls_q = format!("{module}.{cls_name}");
    let cls_id = format!("SYM-{cls_q}");
    let mut cls_data = ClassData::declared(
        Declared {
            module: ModuleName::new(module),
            package: PackageName::new("app"),
            name: cls_name.to_owned(),
            qualified_name: cls_q.clone(),
            parent: None,
            lexical_parent_id: None,
            unique: true,
            visibility: lang_vis(cls_name),
        },
        ClassKind::Class,
    );
    let mut method_recs = Vec::new();
    let mut method_ids = Vec::new();
    for m in methods {
        let rec = fn_or_method_rec(module, evd, Some(&cls_id), m, &format!("{cls_q}.{m}"));
        method_ids.push(rec.fact_id().clone());
        method_recs.push(rec);
    }
    let inv = |kind, definition_ids| MemberInventory {
        definition_ids,
        kind,
        reason: None,
        listed: None,
        schema_version: "1.0.0".to_owned(),
        status: InventoryStatus::Complete,
    };
    cls_data.member_inventories = vec![
        inv(MemberKind::Attribute, Vec::new()),
        inv(MemberKind::Method, method_ids),
    ];
    let mut out = vec![Record {
        id: FactId::new(cls_id.clone()),
        evidence_class: EvidenceClass::Fact,
        area: Area::Source,
        title: cls_q.clone(),
        subjects: vec![cls_q.clone()],
        evidence_ids: vec![EvidenceId::new(evd)],
        fact_ids: Vec::new(),
        data: SymbolFact::Class(cls_data),
    }];
    out.extend(method_recs);
    out
}

pub(super) fn add_ref_edge(reply: &mut archkeel_facts::envelope::Reply, id: &str, target: &str) {
    let rec = Record {
        id: FactId::new(id),
        evidence_class: EvidenceClass::Fact,
        area: Area::CallHierarchy,
        title: format!("ref {id}"),
        subjects: vec!["app.runtime.runner.run".to_owned()],
        evidence_ids: vec![EvidenceId::new("EVD-run")],
        fact_ids: Vec::new(),
        data: ReferenceFact::Reference(ReferenceData::new(
            "session.create_tables".to_owned(),
            (
                ModuleName::new("app.runtime.runner"),
                "app.runtime.runner.run".to_owned(),
            ),
            (Status::Resolved, VocabUse::Attribute),
            vec![target.to_owned()],
        )),
    };
    if let Some(Section::References(list)) = reply
        .facts
        .sections
        .iter_mut()
        .find(|s| matches!(s, Section::References(_)))
    {
        list.push(rec);
    }
}

pub(super) fn add_local_import(
    reply: &mut archkeel_facts::envelope::Reply,
    id: &str,
    (src_file, src_mod): (&str, &str),
    (dst_file, dst_mod): (&str, &str),
    symbol: &str,
    chain: Vec<&str>,
    (is_reexport, route_complete): (bool, bool),
) {
    let evd = format!("EVD-{id}");
    add_import(
        reply,
        id,
        &evd,
        src_file,
        src_mod,
        dst_mod,
        "app",
        Target::Local {
            import_id: FactId::new(id),
            module: ModuleName::new(dst_mod),
            file: dst_file.to_owned(),
            runtime_file: None,
            declaration_file: None,
        },
    );
    if let Some(Section::Imports(list)) = reply
        .facts
        .sections
        .iter_mut()
        .find(|s| matches!(s, Section::Imports(_)))
    {
        if let Some(ImportFact::Import(d)) = list.last_mut().map(|r| &mut r.data) {
            d.symbol = Some(symbol.to_owned());
            d.symbols_known = true;
            d.reexport = is_reexport;
            d.reexport_chain = Some(chain.into_iter().map(str::to_owned).collect());
            d.route_complete = Some(route_complete);
        }
    }
}

pub(super) fn eval_reexport_scenario(
    profile: Profile,
    root_dir: &str,
    io_types: Option<Value>,
    grant_through: Value,
    grant_uses: Value,
    mutate: impl FnOnce(&mut archkeel_facts::envelope::Reply),
) -> Vec<crate::Outcome> {
    let mut root = node("sys");
    root["rules"] = json!([
        rule("REQUIRES", "complete_requires", json!({})),
        rule("INTERFACE", "interface_boundary", json!({})),
    ]);
    let mut io = node("io");
    io["provides"] = json!([{
        "id": "api",
        "operations": [
            {"name": "buffered_exporter_names", "binding": "app.io.api:buffered_exporter_names"},
            {"name": "create_tables", "binding": "app.io.api.ExportSession:create_tables"}
        ]
    }]);
    io["types"] = io_types.unwrap_or_else(|| {
        json!([{
            "kind": "record",
            "name": "ExportSession",
            "binding": "app.io.api:ExportSession",
            "fields": [{"name": "id", "type": "text"}],
            "methods": [{"name": "create_tables", "binding": "app.io.api.ExportSession:create_tables"}]
        }])
    });
    let mut runtime = node("runtime");
    let mut req = json!({
        "component": "io",
        "rationale": "Use ExportSession and registry via io.api",
        "through": grant_through,
    });
    if grant_uses.as_array().is_some_and(|a| !a.is_empty()) {
        req["uses"] = grant_uses;
    }
    runtime["requires"] = json!([req]);
    let ext = if profile == Profile::Python {
        "py"
    } else {
        "ts"
    };
    let root_bytes = root.to_string().into_bytes();
    let built = tree(&[
        ("", root),
        (&format!("{root_dir}/io"), io),
        (&format!("{root_dir}/runtime"), runtime),
    ])
    .expect("tree");

    let file_specs: Vec<(&str, String, &str)> = [
        ("FILE-api", "io/api", "app.io.api"),
        (
            "FILE-sess",
            "io/exporters/session",
            "app.io.exporters.session",
        ),
        (
            "FILE-reg",
            "io/exporters/registry",
            "app.io.exporters.registry",
        ),
        (
            "FILE-mem",
            "io/exporters/memstore",
            "app.io.exporters.memstore",
        ),
        ("FILE-run", "runtime/runner", "app.runtime.runner"),
    ]
    .into_iter()
    .map(|(id, stem, mod_name)| (id, format!("{root_dir}/{stem}.{ext}"), mod_name))
    .collect();
    let files: Vec<(&str, &str, &str, &str)> = file_specs
        .iter()
        .map(|(id, p, m)| (*id, p.as_str(), *m, "app"))
        .collect();
    let mut reply = base_reply(profile, root_dir, &files);
    seed_reexport_symbols(&mut reply, root_dir, ext);
    mutate(&mut reply);

    let ingested = archkeel_admission::ingest_typed(reply).expect("reply ingests");
    let settings = Settings::new(
        "app".to_owned(),
        Some(profile.analysis_capabilities()),
        Vec::new(),
    )
    .with_roots(vec![root_dir.to_owned()])
    .with_producer(Producer::Trusted)
    .with_contract_source(CONTRACT_PATH, &root_bytes);
    let graph = Graph::derive_for(
        &ingested,
        settings,
        &Needs::from_reasons([Need::SignatureConformity]),
        TrojanHorses::default(),
    )
    .expect("graph");
    let model = Model::of_directories(built.comparison(), graph, None)
        .map_err(|r| r.1)
        .expect("model");
    crate::evaluate(&model, None)
}

fn seed_reexport_symbols(reply: &mut archkeel_facts::envelope::Reply, root_dir: &str, ext: &str) {
    for (evd, path) in [
        ("EVD-sess", format!("{root_dir}/io/exporters/session.{ext}")),
        ("EVD-mem", format!("{root_dir}/io/exporters/memstore.{ext}")),
        ("EVD-run", format!("{root_dir}/runtime/runner.{ext}")),
    ] {
        reply.facts.evidence.push(evidence_for(evd, &path));
    }
    if let Some(Section::Symbols(syms)) = reply
        .facts
        .sections
        .iter_mut()
        .find(|s| matches!(s, Section::Symbols(_)))
    {
        syms.extend(class_with_methods(
            "app.io.exporters.session",
            "EVD-sess",
            "ExportSession",
            &["create_tables", "internal_reset"],
        ));
        syms.extend(class_with_methods(
            "app.io.exporters.memstore",
            "EVD-mem",
            "Memstore",
            &["put"],
        ));
        syms.push(fn_or_method_rec(
            "app.runtime.runner",
            "EVD-run",
            None,
            "run",
            "app.runtime.runner.run",
        ));
    }
}

fn add_session_reexport(reply: &mut archkeel_facts::envelope::Reply) {
    add_local_import(
        reply,
        "IMP-reexp-sess",
        ("app/io/api.py", "app.io.api"),
        ("app/io/exporters/session.py", "app.io.exporters.session"),
        "ExportSession",
        vec!["app.io.exporters.session.ExportSession"],
        (true, true),
    );
}

#[test]
fn python_reexport_grant_and_uses_pass_when_covered() {
    // Control 1: re-exported ExportSession + uses.create_tables + buffered_exporter_names PASS.
    let pass = eval_reexport_scenario(
        Profile::Python,
        "app",
        None,
        json!(["api.buffered_exporter_names"]),
        json!([{"type": "ExportSession", "members": ["create_tables"]}]),
        |reply| {
            add_session_reexport(reply);
            add_local_import(
                reply,
                "IMP-call-reg",
                ("app/runtime/runner.py", "app.runtime.runner"),
                ("app/io/exporters/registry.py", "app.io.exporters.registry"),
                "buffered_exporter_names",
                vec![
                    "app.io.api.buffered_exporter_names",
                    "app.io.exporters.registry.buffered_exporter_names",
                ],
                (false, true),
            );
            add_local_import(
                reply,
                "IMP-call-sess",
                ("app/runtime/runner.py", "app.runtime.runner"),
                ("app/io/api.py", "app.io.api"),
                "ExportSession",
                vec![
                    "app.io.api.ExportSession",
                    "app.io.exporters.session.ExportSession",
                ],
                (false, true),
            );
            add_ref_edge(
                reply,
                "REF-ok",
                "app.io.exporters.session.ExportSession.create_tables",
            );
        },
    );
    assert_eq!(verdict(&pass, "REQUIRES"), ("PASS".to_owned(), None));
    assert_eq!(verdict(&pass, "INTERFACE"), ("PASS".to_owned(), None));
}

#[test]
fn python_reexport_rejects_ungranted_members_and_keeps_ambiguous_unknown() {
    let run_py = |reexp, ref_id, target| {
        eval_reexport_scenario(
            Profile::Python,
            "app",
            None,
            json!([]),
            json!([{"type": "ExportSession", "members": ["create_tables"]}]),
            |reply| {
                if reexp {
                    add_session_reexport(reply);
                } else {
                    add_local_import(
                        reply,
                        "IMP-ambig-reexp",
                        ("app/io/api.py", "app.io.api"),
                        ("app/io/exporters/session.py", "app.io.exporters.session"),
                        "ExportSession",
                        vec![],
                        (true, false),
                    );
                }
                add_ref_edge(reply, ref_id, target);
            },
        )
    };
    let fail_mem = run_py(true, "REF-mem", "app.io.exporters.memstore.Memstore.put");
    assert_eq!(verdict(&fail_mem, "REQUIRES").0, "FAIL");

    // An ambiguous ExportSession grant cannot authorize Memstore.put (#2633).
    let unrelated = run_py(false, "REF-other", "app.io.exporters.memstore.Memstore.put");
    assert_eq!(verdict(&unrelated, "REQUIRES").0, "FAIL");

    // Control 2b: ungranted internal member ExportSession.internal_reset FAILS.
    let fail_member = run_py(
        true,
        "REF-secret",
        "app.io.exporters.session.ExportSession.internal_reset",
    );
    assert_eq!(verdict(&fail_member, "REQUIRES").0, "FAIL");

    // Control 3: ambiguous re-export alias stays UNKNOWN (never PASS, never false FAIL).
    let ambiguous = run_py(
        false,
        "REF-ambig",
        "app.io.exporters.session.ExportSession.create_tables",
    );
    assert_eq!(verdict(&ambiguous, "REQUIRES").0, "UNKNOWN");
}

#[test]
fn typescript_reexport_grant_passes_and_ungranted_or_ambiguous_stays_fail_or_unknown() {
    let run_ts = |id, dst, symbol, chain: Vec<&str>, flags| {
        eval_reexport_scenario(
            Profile::TypeScript,
            "src",
            None,
            json!(["api.buffered_exporter_names"]),
            json!([]),
            |reply| {
                add_local_import(
                    reply,
                    id,
                    ("src/runtime/runner.ts", "app.runtime.runner"),
                    dst,
                    symbol,
                    chain,
                    flags,
                );
            },
        )
    };
    let pass = run_ts(
        "IMP-ts-reg",
        ("src/io/exporters/registry.ts", "app.io.exporters.registry"),
        "buffered_exporter_names",
        vec![
            "app.io.api.buffered_exporter_names",
            "app.io.exporters.registry.buffered_exporter_names",
        ],
        (false, true),
    );
    assert_eq!(verdict(&pass, "REQUIRES"), ("PASS".to_owned(), None));
    assert_eq!(verdict(&pass, "INTERFACE"), ("PASS".to_owned(), None));

    let fail_mem = run_ts(
        "IMP-ts-mem",
        ("src/io/exporters/memstore.ts", "app.io.exporters.memstore"),
        "Memstore",
        vec!["app.io.exporters.memstore.Memstore"],
        (false, true),
    );
    assert_eq!(verdict(&fail_mem, "REQUIRES").0, "FAIL");

    let ambiguous = run_ts(
        "IMP-ts-ambig",
        ("src/io/api.ts", "app.io.api"),
        "buffered_exporter_names",
        vec![],
        (false, false),
    );
    assert_eq!(verdict(&ambiguous, "REQUIRES").0, "UNKNOWN");
}
