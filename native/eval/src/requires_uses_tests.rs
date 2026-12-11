// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_contract::testing::{node, tree};
use archkeel_facts::data::{CallableData, ClassData, Declared, ReferenceData};
use archkeel_facts::door::{Binding, Site, Use};
use archkeel_facts::envelope::{Profile, Reply, Target};
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName, PackageName};
use archkeel_facts::nested::{AttributeDeclaration, MemberInventory, Parameter, VisibilityDetail};
use archkeel_facts::nullable::Nullable;
use archkeel_facts::sections::Section;
use archkeel_facts::vocab::{
    Area, ClassKind, EvidenceClass, InventoryStatus, MemberKind, Status, Use as VocabUse,
};
use archkeel_facts::{Record, ReferenceFact, SymbolFact};
use archkeel_model::{Graph, Model, Need, Needs, Producer, Settings, TrojanHorses};
use serde_json::{json, Value};

use crate::evidence_scope_tests::{
    add_import, add_whole_scope_gap, base_reply, evidence_for, CONTRACT_PATH,
};
use crate::rule_kind_tests::rule;
use crate::tree_tests::verdict;
use crate::window_approval::WindowApprovals;

fn vis(kind: &str, name: &str) -> VisibilityDetail {
    VisibilityDetail {
        basis: if kind == "public" {
            "declared"
        } else {
            "language"
        }
        .to_owned(),
        kind: kind.to_owned(),
        spelling: if kind == "public" {
            "pub".to_owned()
        } else {
            name.to_owned()
        },
    }
}

pub(super) fn eval_python_requires(
    consumer_requires: Value,
    build: impl FnOnce(&mut Reply),
) -> Vec<crate::Outcome> {
    eval_profile_requires(Profile::Python, consumer_requires, build)
}

fn eval_profile_requires(
    profile: Profile,
    consumer_requires: Value,
    build: impl FnOnce(&mut Reply),
) -> Vec<crate::Outcome> {
    let mut root = node("sys");
    root["rules"] = json!([rule("REQ", "complete_requires", json!({}))]);
    let mut provider = node("provider");
    provider["types"] = json!([
        {
            "kind": "record",
            "name": "Order",
            "binding": "app.provider:Order",
            "fields": [
                {"name": "total", "type": "integer"},
                {"name": "secret", "type": "text"}
            ]
        },
        {
            "kind": "opaque",
            "name": "Token",
            "binding": "app.provider:Token"
        }
    ]);
    provider["provides"] = json!([{
        "id": "api",
        "operations": [{
            "name": "ping",
            "binding": "app.provider:ping",
            "signature": {"parameters": [], "returns": "bool"}
        }]
    }]);
    let mut consumer = node("consumer");
    consumer["requires"] = consumer_requires;
    let root_bytes = root.to_string().into_bytes();
    let built = tree(&[
        ("", root),
        ("app/provider", provider),
        ("app/consumer", consumer),
    ])
    .expect("tree");

    let mut reply = base_reply(
        profile,
        "app",
        &[
            ("FILE-p", "app/provider/__init__.py", "app.provider", "app"),
            ("FILE-c", "app/consumer/__init__.py", "app.consumer", "app"),
        ],
    );
    build(&mut reply);
    let ingested = archkeel_store::ingest_typed(reply).expect("reply ingests");
    let settings = Settings::new("app".to_owned(), profile.as_str().to_owned(), Vec::new())
        .with_roots(vec!["app".to_owned()])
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
    let scope = crate::proof::Scope::of(&model);
    crate::evaluate_scanned(&model, None, None, &WindowApprovals::default(), &scope)
}

fn make_py_class(id: &str, name: &str, attrs: Vec<(&str, &str)>) -> Record<SymbolFact> {
    let qual = format!("app.provider.{name}");
    let mut data = ClassData::declared(
        Declared {
            module: ModuleName::new("app.provider"),
            package: PackageName::new("app"),
            name: name.to_owned(),
            qualified_name: qual.clone(),
            parent: None,
            lexical_parent_id: None,
            unique: true,
            visibility: vis("public", name),
        },
        ClassKind::Class,
    );
    let decls: Vec<AttributeDeclaration> = attrs
        .into_iter()
        .map(|(aid, aname)| AttributeDeclaration {
            annotation: Some("int".to_owned()),
            constant: Nullable::Absent,
            decorator_evidence_ids: None,
            decorators: None,
            definition_id: FactId::new(aid),
            evidence_ids: vec![EvidenceId::new("EVD-FILE-p")],
            inferred_builtin_type: None,
            literal_value: None,
            name: aname.to_owned(),
            is_static: None,
            visibility: vis("public", aname),
        })
        .collect();
    let ids: Vec<FactId> = decls.iter().map(|d| d.definition_id.clone()).collect();
    data.member_inventories = vec![
        MemberInventory {
            definition_ids: ids,
            kind: MemberKind::Attribute,
            reason: None,
            schema_version: "1.0.0".to_owned(),
            status: InventoryStatus::Complete,
        },
        MemberInventory {
            definition_ids: Vec::new(),
            kind: MemberKind::Method,
            reason: None,
            schema_version: "1.0.0".to_owned(),
            status: InventoryStatus::Complete,
        },
    ];
    data.attribute_declarations = decls;
    Record {
        id: FactId::new(id),
        evidence_class: EvidenceClass::Fact,
        area: Area::Source,
        title: qual.clone(),
        subjects: vec![qual],
        evidence_ids: vec![EvidenceId::new("EVD-FILE-p")],
        fact_ids: Vec::new(),
        data: SymbolFact::Class(data),
    }
}

pub(super) fn push_python_provider_symbols(reply: &mut Reply) {
    let mut caller = CallableData::declared(
        Declared {
            module: ModuleName::new("app.consumer"),
            package: PackageName::new("app"),
            name: "run".to_owned(),
            qualified_name: "app.consumer.run".to_owned(),
            parent: None,
            lexical_parent_id: None,
            unique: true,
            visibility: vis("public", "run"),
        },
        None,
    );
    caller.signature_complete = Some(true);
    caller.parameters = vec![Parameter {
        name: "x".to_owned(),
        kind: "positional".to_owned(),
        annotation: None,
        annotation_evidence_id: None,
        position_evidence_id: None,
        default: None,
        default_known: true,
        shape: None,
    }];
    let caller_rec = Record {
        id: FactId::new("SYM-run"),
        evidence_class: EvidenceClass::Fact,
        area: Area::Source,
        title: "app.consumer.run".to_owned(),
        subjects: vec!["app.consumer.run".to_owned()],
        evidence_ids: vec![EvidenceId::new("EVD-FILE-c")],
        fact_ids: Vec::new(),
        data: SymbolFact::Function(caller),
    };
    if let Some(Section::Symbols(list)) = reply
        .facts
        .sections
        .iter_mut()
        .find(|s| matches!(s, Section::Symbols(_)))
    {
        list.push(make_py_class(
            "SYM-Order",
            "Order",
            vec![("FLD-total", "total"), ("FLD-secret", "secret")],
        ));
        list.push(make_py_class(
            "SYM-Token",
            "Token",
            vec![("FLD-raw", "raw")],
        ));
        list.push(caller_rec);
    }
}

pub(super) fn push_ref_edge(reply: &mut Reply, id: &str, target: Option<&str>, status: Status) {
    let rec = Record {
        id: FactId::new(id),
        evidence_class: EvidenceClass::Fact,
        area: Area::CallHierarchy,
        title: format!("ref {id}"),
        subjects: vec!["app.consumer.run".to_owned()],
        evidence_ids: vec![EvidenceId::new("EVD-FILE-c")],
        fact_ids: Vec::new(),
        data: ReferenceFact::Reference(ReferenceData::new(
            "order.attr".to_owned(),
            (
                ModuleName::new("app.consumer"),
                "app.consumer.run".to_owned(),
            ),
            (status, VocabUse::Attribute),
            target.into_iter().map(str::to_owned).collect(),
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

#[test]
fn grant_obligation_pass_fail_and_incomplete_coverage_unknown() {
    let reqs = json!([{
        "component": "provider",
        "rationale": "Must call ping.",
        "through": ["api.ping"],
        "obligation": "required"
    }]);

    // PASS: observed crossing exists.
    let pass = eval_python_requires(reqs.clone(), |reply| {
        add_import(
            reply,
            "IMP-1",
            "EVD-IMP-1",
            "app/consumer/__init__.py",
            "app.consumer",
            "app.provider",
            "app",
            Target::Local {
                import_id: FactId::new("IMP-1"),
                module: ModuleName::new("app.provider"),
                file: "app/provider/__init__.py".to_owned(),
                runtime_file: None,
                declaration_file: None,
            },
        );
        let imports = reply
            .facts
            .sections
            .iter_mut()
            .find_map(|s| match s {
                Section::Imports(list) => Some(list),
                _ => None,
            })
            .expect("imports section");
        if let Some(archkeel_facts::sections::ImportFact::Import(d)) =
            imports.last_mut().map(|r| &mut r.data)
        {
            d.symbol = Some("ping".to_owned());
            d.symbols_known = true;
            d.reexport_chain = Some(vec!["app.provider.ping".to_owned()]);
        }
    });
    assert_eq!(verdict(&pass, "REQ"), ("PASS".to_owned(), None));

    // FAIL: zero observed usage and consumer coverage is complete.
    let fail = eval_python_requires(reqs.clone(), |_| {});
    assert_eq!(verdict(&fail, "REQ").0, "FAIL");

    // UNKNOWN: zero observed usage and consumer has a coverage gap.
    let unknown = eval_python_requires(reqs, |reply| {
        add_whole_scope_gap(reply, "EVD-gap", "app/consumer/__init__.py", "app.consumer");
    });
    assert_eq!(verdict(&unknown, "REQ").0, "UNKNOWN");
}

#[test]
fn grant_uses_and_opaque_member_checks_pass_fail_and_unknown() {
    let uses_total = json!([{
        "component": "provider",
        "rationale": "Read Order.total only.",
        "through": [],
        "uses": [{"type": "Order", "members": ["total"]}]
    }]);

    // PASS: accesses only Order.total
    let pass = eval_python_requires(uses_total.clone(), |reply| {
        push_python_provider_symbols(reply);
        push_ref_edge(
            reply,
            "REF-1",
            Some("app.provider.Order.total"),
            Status::Resolved,
        );
    });
    assert_eq!(verdict(&pass, "REQ"), ("PASS".to_owned(), None));
    assert!(pass
        .iter()
        .flat_map(|outcome| outcome.access_decisions())
        .any(|decision| {
            decision.fact_id.as_deref() == Some("REF-1")
                && decision.verdict == crate::AccessVerdict::Covered
        }));

    // FAIL: accesses forbidden Order.secret
    let fail_uses = eval_python_requires(uses_total.clone(), |reply| {
        push_python_provider_symbols(reply);
        push_ref_edge(
            reply,
            "REF-2",
            Some("app.provider.Order.secret"),
            Status::Resolved,
        );
    });
    assert_eq!(verdict(&fail_uses, "REQ").0, "FAIL");
    assert!(fail_uses
        .iter()
        .flat_map(|outcome| outcome.violations())
        .any(|violation| {
            matches!(violation, crate::Violation::Unrequired { cited, .. }
            if cited.import.as_deref() == Some("REF-2"))
        }));
    let two_sites = eval_python_requires(uses_total.clone(), |reply| {
        push_python_provider_symbols(reply);
        for id in ["REF-2", "REF-3"] {
            push_ref_edge(
                reply,
                id,
                Some("app.provider.Order.secret"),
                Status::Resolved,
            );
        }
    });
    let rows: Vec<_> = two_sites
        .iter()
        .flat_map(|outcome| outcome.violations())
        .filter_map(|violation| match violation {
            crate::Violation::Unrequired { id, cited, .. } => Some((id, &cited.import)),
            _ => None,
        })
        .collect();
    assert_eq!(rows.len(), 2);
    assert_ne!(rows[0].0, rows[1].0);
    assert_ne!(rows[0].1, rows[1].1);

    // FAIL: accesses Token.raw on an opaque type without member grant
    let uses_token_op = json!([{
        "component": "provider",
        "rationale": "Use Token opaquely via ping.",
        "through": ["api.ping"]
    }]);
    let fail_opaque = eval_python_requires(uses_token_op, |reply| {
        push_python_provider_symbols(reply);
        push_ref_edge(
            reply,
            "REF-3",
            Some("app.provider.Token.raw"),
            Status::Resolved,
        );
    });
    assert_eq!(verdict(&fail_opaque, "REQ").0, "FAIL");

    // UNKNOWN: unresolved edge when consumer uses grant.uses
    let unknown_edge = eval_python_requires(uses_total, |reply| {
        push_python_provider_symbols(reply);
        push_ref_edge(reply, "REF-4", None, Status::Unresolved);
    });
    assert_eq!(verdict(&unknown_edge, "REQ").0, "UNKNOWN");
}

#[test]
fn rust_written_doors_holds_unknown_when_grant_uses_cannot_identify_member() {
    let mut root = node("sys");
    root["rules"] = json!([rule("REQ", "complete_requires", json!({}))]);
    let mut provider = node("provider");
    provider["types"] = json!([{
        "kind": "record",
        "name": "Order",
        "binding": "native.provider:Order",
        "fields": [{"name": "total", "type": "integer"}]
    }]);
    let mut consumer = node("consumer");
    consumer["requires"] = json!([{
        "component": "provider",
        "rationale": "Read Order.total only.",
        "through": [],
        "uses": [{"type": "Order", "members": ["total"]}]
    }]);
    let root_bytes = root.to_string().into_bytes();
    let built = tree(&[
        ("", root),
        ("crates/provider", provider),
        ("crates/consumer", consumer),
    ])
    .expect("tree");

    let mut reply = base_reply(
        Profile::Rust,
        "crates",
        &[
            (
                "FILE-p",
                "crates/provider/src/lib.rs",
                "native.provider",
                "native",
            ),
            (
                "FILE-c",
                "crates/consumer/src/lib.rs",
                "native.consumer",
                "native",
            ),
        ],
    );
    reply
        .facts
        .evidence
        .push(evidence_for("EVD-field", "crates/consumer/src/lib.rs"));
    let sites = reply.facts.written_sites.as_mut().expect("written_sites");
    sites.configurations[0].bindings = vec![Binding {
        module: "native.provider".to_owned(),
        name: "Order".to_owned(),
        identity: "ID-Order".to_owned(),
        exposed: true,
    }];
    sites.configurations[0].sites = vec![Site {
        source: "native.consumer".to_owned(),
        target_kind: None,
        other_crate: false,
        evidence: "EVD-field".to_owned(),
        identity: None,
        used: Use::Operation {
            module: Some("native.provider".to_owned()),
            facade: None,
            name: "Order".to_owned(),
            owner: Some("ID-Order".to_owned()),
            callable: "HASH-field".to_owned(),
            nominal: true,
            implementation: None,
        },
    }];

    let ingested = archkeel_store::ingest_typed(reply).expect("rust reply ingests");
    let settings = Settings::new(
        "native".to_owned(),
        Profile::Rust.as_str().to_owned(),
        Vec::new(),
    )
    .with_roots(vec!["crates".to_owned()])
    .with_producer(Producer::Trusted)
    .with_contract_source(CONTRACT_PATH, &root_bytes);
    let graph = Graph::derive_for(
        &ingested,
        settings,
        &Needs::default(),
        TrojanHorses::default(),
    )
    .expect("graph");
    let model = Model::of_directories(built.comparison(), graph, None)
        .map_err(|r| r.1)
        .expect("model");
    let out = crate::evaluate(&model, None);
    assert_eq!(verdict(&out, "REQ").0, "UNKNOWN");
}

#[test]
fn typescript_structural_symbols_without_symbol_sites_holds_unknown_for_grant_uses() {
    let uses_total = json!([{
        "component": "provider",
        "rationale": "Read Order.total only.",
        "through": [],
        "uses": [{"type": "Order", "members": ["total"]}]
    }]);
    let out = eval_profile_requires(
        Profile::TypeScript,
        uses_total,
        push_python_provider_symbols,
    );
    let (status, reason) = verdict(&out, "REQ");
    assert_eq!(status, "UNKNOWN");
    assert!(
        reason.as_ref().is_some_and(|why| {
            why.to_string()
                .contains("collector states no member-access evidence for grant.uses")
        }),
        "{reason:?}"
    );
}
