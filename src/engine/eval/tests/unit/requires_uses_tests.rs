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
    eval_profile_requires(Profile::Python, consumer_requires, false, build)
}

fn eval_profile_requires(
    profile: Profile,
    consumer_requires: Value,
    static_structure: bool,
    build: impl FnOnce(&mut Reply),
) -> Vec<crate::Outcome> {
    evaluate_provider(profile, consumer_requires, static_structure, |_| {}, build)
}

fn evaluate_provider(
    profile: Profile,
    consumer_requires: Value,
    static_structure: bool,
    configure: impl FnOnce(&mut Value),
    build: impl FnOnce(&mut Reply),
) -> Vec<crate::Outcome> {
    let needs = Needs::from_reasons([Need::SignatureConformity]);
    evaluate_with(
        &needs,
        (profile, Producer::Trusted, static_structure),
        consumer_requires,
        configure,
        build,
    )
}

fn evaluate_with(
    needs: &Needs,
    (profile, producer, static_structure): (Profile, Producer, bool),
    consumer_requires: Value,
    configure: impl FnOnce(&mut Value),
    build: impl FnOnce(&mut Reply),
) -> Vec<crate::Outcome> {
    let mut root = node("sys");
    if static_structure {
        root["contract_mode"] = json!("static_structure");
    }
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
    provider["provides"] = json!([
        {
            "id": "api",
            "operations": [{
                "name": "ping",
                "binding": "app.provider:ping",
                "signature": {"parameters": [], "returns": "bool"}
            }]
        },
        {
            "id": "order",
            "operations": [],
            "uses": [{"type": "Order", "members": ["total"]}]
        }
    ]);
    configure(&mut provider);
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
    let ingested = archkeel_admission::ingest_typed(reply).expect("reply ingests");
    let settings = Settings::new(
        "app".to_owned(),
        Some(profile.analysis_capabilities()),
        Vec::new(),
    )
    .with_roots(vec!["app".to_owned()])
    .with_producer(producer)
    .with_contract_source(CONTRACT_PATH, &root_bytes);
    let graph =
        Graph::derive_for(&ingested, settings, needs, TrojanHorses::default()).expect("graph");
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
            shape: None,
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
            listed: None,
            schema_version: "1.0.0".to_owned(),
            status: InventoryStatus::Complete,
        },
        MemberInventory {
            definition_ids: Vec::new(),
            kind: MemberKind::Method,
            reason: None,
            listed: None,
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
        omittable: Some(false),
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

#[path = "requires_obligation_tests.rs"]
mod obligation_tests;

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
        push_ref_edge(reply, "REF-unresolved", None, Status::Unresolved);
    });
    assert_eq!(verdict(&two_sites, "REQ").0, "FAIL");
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

    // Rejected facade fallback (#3195):
    // | Defining grant | No facade | Facade allows | Facade denies | Facade ambiguous |
    // | None           | Main      | PASS          | FAIL          | UNKNOWN          |
    // | Without type   | Main      | PASS          | FAIL          | UNKNOWN          |
    // | Allows         | PASS      | PASS          | PASS          | PASS             |
    // | Denies         | FAIL      | FAIL          | FAIL          | FAIL             |
    // A grant without the type can still leave an opaque member denied on main.
    // A facade grant must not turn that denial into PASS.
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
    let held = unknown_edge
        .iter()
        .flat_map(|outcome| outcome.access_decisions())
        .find(|row| row.fact_id.as_deref() == Some("REF-4"))
        .unwrap();
    assert_eq!(
        held.reason.as_deref(),
        Some("unresolved member reference cannot verify grant.uses")
    );
}

#[path = "requires_written_uses_tests.rs"]
mod written_uses_tests;

#[path = "requires_projection_tests.rs"]
mod projection_tests;

#[path = "requires_held_site_tests.rs"]
mod held_site_tests;

#[path = "requires_selected_record_tests.rs"]
mod selected_record_tests;

#[test]
fn typescript_structural_symbols_without_symbol_sites_holds_unknown_for_grant_uses() {
    let direct = json!({
        "component": "provider",
        "rationale": "Read Order.total only.",
        "through": [],
        "uses": [{"type": "Order", "members": ["total"]}]
    });
    let whole = json!({
        "component": "provider",
        "rationale": "Read Order.total through the order interface.",
        "through": ["order"]
    });
    for grant in [direct, whole] {
        for mode in [false, true] {
            let out = eval_profile_requires(
                Profile::TypeScript,
                json!([grant.clone()]),
                mode,
                push_python_provider_symbols,
            );
            let (status, reason) = verdict(&out, "REQ");
            assert_eq!(status, "UNKNOWN");
            assert!(
                reason.as_ref().is_some_and(|why| {
                    why.to_string()
                        .contains("member reads of the TypeScript code were not checked")
                }),
                "{reason:?}"
            );
        }
    }
}

/// Give one reference a definition id of another scope, so that Model refuses the table.
fn push_contradiction(reply: &mut Reply) {
    push_ref_edge(reply, "REF-refused", None, Status::Unresolved);
    let sections = reply.facts.sections.iter_mut();
    let references = sections.filter_map(|section| match section {
        Section::References(records) => records.last_mut(),
        _ => None,
    });
    for record in references {
        if let ReferenceFact::Reference(data) = &mut record.data {
            data.source_definition_id = Nullable::Value(FactId::new("SYM-Order"));
        }
    }
}

/// AD-4555: an `opaque` type without a grant with `uses`, and a required grant without a seen use.
#[test]
fn a_missing_table_holds_a_restriction_and_a_required_grant() {
    let requested = || Needs::from_reasons([Need::SignatureConformity]);
    let nothing = || Needs::from_reasons([]);
    let read = |reply: &mut Reply| {
        let member = Some("app.provider.Token.raw");
        push_ref_edge(reply, "REF-raw", member, Status::Resolved);
    };
    let unused = |_: &mut Reply| {};
    let keep = |_: &mut Reply| {};
    let refused = "the symbol facts are not consistent";
    let grant = json!({"component": "provider", "rationale": "Ping it.", "through": ["api"]});
    let mut required = grant.clone();
    required["obligation"] = json!("required");
    // A read of the opaque member is a violation. A required grant without a use is one too.
    type Step<'a> = &'a dyn Fn(&mut Reply);
    let consumers: [(Value, Step<'_>); 2] = [(grant, &read), (required, &unused)];
    let tables: [(Needs, Step<'_>, &str, &str); 3] = [
        (requested(), &keep, "FAIL", ""),
        (requested(), &push_contradiction, "UNKNOWN", refused),
        (
            nothing(),
            &keep,
            "UNKNOWN",
            "did not request the symbol table",
        ),
    ];
    for (grant, uses) in &consumers {
        for (needs, change, expected, cause) in &tables {
            let build = |reply: &mut Reply| {
                push_python_provider_symbols(reply);
                uses(reply);
                change(reply);
            };
            let profile = (Profile::Python, Producer::Trusted, false);
            let out = evaluate_with(needs, profile, json!([grant]), |_| {}, build);
            let (status, reason) = verdict(&out, "REQ");
            let why = reason.map_or_else(String::new, |why| why.to_string());
            assert_eq!(&status, expected, "{grant} {why}");
            assert!(why.contains(cause), "{grant} {why}");
        }
    }
}

/// AD-4522: the import rules check an item of a module, also when it has no record.
#[test]
fn a_named_target_without_a_record_holds_only_as_a_member() {
    let grant = json!({
        "component": "provider",
        "rationale": "Read Order.total only.",
        "through": [],
        "uses": [{"type": "Order", "members": ["total"]}]
    });
    for (target, expected) in [
        ("app.provider.wrapped", "PASS"),
        ("app.provider.Order.late", "UNKNOWN"),
        ("app.provider.Order.Inner.late", "UNKNOWN"),
        ("app.consumer.Own.late", "PASS"),
    ] {
        for mode in [false, true] {
            let out = eval_profile_requires(Profile::Python, json!([grant]), mode, |reply| {
                push_python_provider_symbols(reply);
                push_ref_edge(reply, "REF-late", Some(target), Status::Resolved);
            });
            let (status, reason) = verdict(&out, "REQ");
            assert_eq!(status, expected, "{target} {reason:?}");
        }
    }
}

/// Give the last reference these targets, or the written member of an unknown class.
fn set_classes(reply: &mut Reply, targets: &[&str], member: Option<&str>) {
    let sections = reply.facts.sections.iter_mut();
    let rows = sections.filter_map(|section| match section {
        Section::References(rows) => rows.last_mut(),
        _ => None,
    });
    for row in rows {
        if let ReferenceFact::Reference(read) = &mut row.data {
            read.targets = targets.iter().map(|name| (*name).to_owned()).collect();
            read.candidate_count = i64::try_from(targets.len()).ok();
            read.open_member = member.map(str::to_owned);
        }
    }
}

fn classes(reply: &mut Reply) -> impl Iterator<Item = &mut ClassData> {
    let sections = reply.facts.sections.iter_mut();
    let rows = sections.filter_map(|section| match section {
        Section::Symbols(rows) => Some(rows),
        _ => None,
    });
    rows.flatten().filter_map(Record::class_mut)
}

/// State that a type checker listed the members of each class and found no other member.
fn list_members(reply: &mut Reply, listed: bool) {
    for class in classes(reply) {
        for inventory in &mut class.member_inventories {
            inventory.listed = listed.then(Vec::new);
        }
    }
}

/// AD-4112, amendment: the classes of the value decide in both modes.
#[test]
fn the_known_classes_or_the_member_name_decide_a_restricted_access() {
    let grant = json!({
        "component": "provider",
        "rationale": "Read Order.total only.",
        "through": [],
        "uses": [{"type": "Order", "members": ["total"]}]
    });
    let total = "app.provider.Order.total";
    let outside = "pathlib.PurePath.name";
    for (targets, member, expected) in [
        // The list of classes is complete.
        (vec![total], None, "PASS"),
        (vec!["app.provider.Order.secret"], None, "FAIL"),
        (vec![total, outside], None, "PASS"),
        (vec![total, "app.provider.Token.raw"], None, "UNKNOWN"),
        (vec![total, "app.provider.Order.late"], None, "UNKNOWN"),
        // The list is not complete. The name decides, also when one class grants the member.
        (vec![], Some("total"), "UNKNOWN"),
        (vec![], Some("raw"), "UNKNOWN"),
        (vec![], Some("append"), "PASS"),
        // Without the list of its members, a restricted class can declare each name.
        (vec![], Some("unlisted"), "UNKNOWN"),
    ] {
        for mode in [false, true] {
            let out = eval_profile_requires(Profile::Python, json!([grant]), mode, |reply| {
                push_python_provider_symbols(reply);
                list_members(reply, member != Some("unlisted"));
                let status = member.map_or(Status::Resolved, |_| Status::Unresolved);
                push_ref_edge(reply, "REF-open", None, status);
                set_classes(reply, &targets, member);
            });
            let (status, reason) = verdict(&out, "REQ");
            assert_eq!(status, expected, "{targets:?} {member:?} {mode} {reason:?}");
        }
    }
}

/// The verdict of a read of `Order.member` beside the targets `others`.
fn planned_read(member: &str, planned: bool, others: &[&str]) -> String {
    let grant = json!({
        "component": "provider",
        "rationale": "Use the module.",
        "through": [],
        "modules": ["app.provider"]
    });
    let configure = |provider: &mut Value| {
        let name = if planned { member } else { "other" };
        let binding = format!("app.provider.Order:{name}");
        let operation = json!({"name": name, "binding": binding, "lifecycle": "planned"});
        provider["provides"] = json!([{"id": "plan", "operations": [operation]}]);
    };
    let out = evaluate_provider(Profile::Python, json!([grant]), false, configure, |reply| {
        push_python_provider_symbols(reply);
        list_members(reply, true);
        let rows = classes(reply).flat_map(|class| &mut class.member_inventories);
        rows.filter(|row| row.kind == MemberKind::Attribute)
            .for_each(|row| row.listed = Some(vec!["late".to_owned()]));
        push_ref_edge(reply, "REF-planned", None, Status::Resolved);
        let read = format!("app.provider.Order.{member}");
        set_classes(reply, &[&[read.as_str()], others].concat(), None);
    });
    verdict(&out, "REQ").0
}

/// The use of a planned member is a violation, whatever its kind.
#[test]
fn a_planned_field_or_property_is_denied() {
    // The source records the field `total`. Only the type report lists the property `late`.
    for member in ["total", "late"] {
        assert_eq!(planned_read(member, false, &[]), "PASS", "{member}");
        assert_eq!(planned_read(member, true, &[]), "FAIL", "{member}");
        let library = ["pathlib.PurePath.name"];
        assert_eq!(planned_read(member, true, &library), "UNKNOWN", "{member}");
    }
}

/// A class with no statement about one kind of its members can declare each name.
#[test]
fn a_missing_list_of_members_holds_an_open_access() {
    let grant = json!({
        "component": "provider",
        "rationale": "Read Order.total only.",
        "through": [],
        "uses": [{"type": "Order", "members": ["total"]}]
    });
    let (fields, methods) = (MemberKind::Attribute, MemberKind::Method);
    // The admission refuses a class without a row for each kind, so only `listed` can be absent.
    for (stated, expected) in [
        (vec![fields, methods], "PASS"),
        (vec![methods], "UNKNOWN"),
        (vec![fields], "UNKNOWN"),
        (vec![], "UNKNOWN"),
    ] {
        let out = eval_profile_requires(Profile::Python, json!([grant]), true, |reply| {
            push_python_provider_symbols(reply);
            list_members(reply, true);
            let rows = classes(reply).flat_map(|class| &mut class.member_inventories);
            for row in rows.filter(|row| !stated.contains(&row.kind)) {
                row.listed = None;
            }
            push_ref_edge(reply, "REF-open", None, Status::Unresolved);
            set_classes(reply, &[], Some("append"));
        });
        let (status, reason) = verdict(&out, "REQ");
        assert_eq!(status, expected, "{stated:?} {reason:?}");
    }
}

/// Rust without compiler facts: the collector has symbols, but nothing states who reads `Token`.
#[test]
fn rust_without_compiler_facts_holds_a_member_restriction() {
    let grant = json!({"component": "provider", "rationale": "Ping it.", "through": ["api"]});
    let mut required = grant.clone();
    required["obligation"] = json!("required");
    for producer in [Producer::External, Producer::Trusted] {
        for grant in [&grant, &required] {
            let needs = Needs::from_reasons([Need::SignatureConformity]);
            let build = |reply: &mut Reply| reply.facts.written_sites = None;
            let profile = (Profile::Rust, producer, false);
            let out = evaluate_with(&needs, profile, json!([grant]), |_| {}, build);
            assert_eq!(verdict(&out, "REQ").0, "UNKNOWN", "{producer:?} {grant}");
            let mut holds = out.iter().flat_map(|outcome| outcome.result().holds());
            assert!(
                holds.any(|why| why
                    .to_string()
                    .contains("member reads of the Rust code were not checked")),
                "{producer:?} {grant}"
            );
        }
    }
}

#[test]
fn missing_source_definition_reports_module_not_package_root() {
    let grant = json!([{"component": "provider", "rationale": "Ping it.", "through": ["api"]}]);
    let out = eval_profile_requires(Profile::Python, grant, true, |reply| {
        push_python_provider_symbols(reply);
        list_members(reply, true);
        push_ref_edge(
            reply,
            "REF-dec",
            Some("app.provider.Token.raw"),
            Status::Resolved,
        );
        let refs = reply.facts.sections.iter_mut().find_map(|s| match s {
            Section::References(list) => list.last_mut(),
            _ => None,
        });
        if let Some(ReferenceFact::Reference(data)) = refs.map(|r| &mut r.data) {
            data.source_module = ModuleName::new("app.consumer".to_owned());
            data.source_scope = "app.consumer".to_owned();
            data.source_definition_id = Nullable::Null;
        }
    });
    assert_eq!(verdict(&out, "REQ").0, "FAIL");
    let source = out
        .iter()
        .flat_map(|o| o.violations())
        .find_map(|v| match v {
            crate::Violation::Unrequired { cited, .. } => Some(cited.source_module().to_owned()),
            _ => None,
        });
    assert_eq!(source.as_deref(), Some("app.consumer"));
}
