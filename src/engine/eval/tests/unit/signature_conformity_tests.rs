// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_contract::{DeclaredParameter, DeclaredSignature, DeclaredType, ParameterKind};
use archkeel_facts::reason::GapKind;
use archkeel_model::{Hygiene, Reason, SymbolParam, SymbolReceiver, SymbolSignature};

use super::{compare_parts, receiver_skip, Found};

fn signature(names: &[&str]) -> SymbolSignature {
    SymbolSignature {
        parameters: names
            .iter()
            .map(|name| SymbolParam {
                name: (*name).to_owned(),
                annotation: None,
                shape: None,
                kind: ParameterKind::Positional,
                default: None,
                default_known: true,
                omittable: None,
            })
            .collect(),
        returns: None,
        returns_shape: None,
    }
}

/// No parameter name is read as a receiver: only the measured evidence decides.
#[test]
fn the_receiver_comes_from_the_measured_evidence_and_never_from_a_name() {
    let named = signature(&["self", "amount"]);
    assert_eq!(receiver_skip(&SymbolReceiver::None, &named), Some(0));
    assert_eq!(receiver_skip(&SymbolReceiver::NotMeasured, &named), None);
    assert_eq!(
        receiver_skip(&SymbolReceiver::Parameter("self".to_owned()), &named),
        Some(1)
    );
    // The measured receiver is not the first parameter: the evidence disagrees with the signature.
    assert_eq!(
        receiver_skip(&SymbolReceiver::Parameter("this".to_owned()), &named),
        None
    );
}

#[test]
fn a_default_cannot_supply_missing_omission_evidence() {
    let declared = DeclaredParameter {
        name: "amount".into(),
        ty: DeclaredType::Name("integer".into()),
        omittable: true,
    };
    let mut observed = signature(&["amount"]);
    let param = &mut observed.parameters[0];
    param.default = Some("1".into());
    param.shape = Some(archkeel_facts::type_shape::TypeShape::Primitive {
        text: "integer".into(),
        name: "integer".into(),
    });
    let mut found = Found::default();
    super::parameter_of(&Default::default(), &declared, param, &mut found);
    assert!(found.differences.is_empty());
    assert_eq!(found.unmeasured, ["argument omission not measured: amount"]);
}

#[test]
fn missing_or_mismatched_receiver_evidence_reports_receiver_not_measured() {
    let declared = DeclaredSignature {
        component: "lib".to_owned(),
        operation: "api.decide".to_owned(),
        declaration: "provides.api.decide".to_owned(),
        binding: Some("app.lib.impl.Service:decide".to_owned()),
        parameters: vec![DeclaredParameter {
            name: "amount".to_owned(),
            ty: DeclaredType::Name("integer".to_owned()),
            omittable: false,
        }],
        returns: DeclaredType::Name("bool".to_owned()),
        is_async: false,
        errors: Vec::new(),
    };
    let mut observed = signature(&["self", "amount"]);
    observed.parameters[1].annotation = Some("int".to_owned());
    observed.returns = Some("bool".to_owned());
    observed.returns_shape = Some(archkeel_facts::type_shape::TypeShape::Primitive {
        text: "bool".into(),
        name: "bool".into(),
    });

    for receiver in [
        SymbolReceiver::NotMeasured,
        SymbolReceiver::Parameter("this".to_owned()),
    ] {
        let mut found = Found::default();
        compare_parts(
            &Default::default(),
            &declared,
            false,
            &receiver,
            &observed,
            &mut found,
        );
        assert!(found.differences.is_empty());
        assert_eq!(found.unmeasured, ["receiver not measured"]);
        let reason = Reason::Hygiene(Hygiene::keyed(
            GapKind::SignatureUnmeasured,
            found.unmeasured.join("; "),
            &declared.component,
            vec![declared.operation.clone()],
        ));
        assert_eq!(
            archkeel_model::gap_kind(&reason),
            GapKind::SignatureUnmeasured
        );
    }
}

#[test]
fn missing_signatures_keep_the_source_label() {
    use archkeel_contract::testing::{node, tree};
    use archkeel_facts::envelope::Profile;
    use archkeel_model::{Producer, Settings};
    use serde_json::json;

    use crate::evidence_scope_tests::{base_reply, CONTRACT_PATH};
    use crate::rule_kind_tests::rule;

    let mut root = node("sys");
    root["rules"] = json!([rule("SIG", "signature_conformity", json!({}))]);
    let mut provider = node("provider");
    provider["provides"] = json!([{"id": "api", "operations": [{"name": "charge", "binding": "native.provider:charge", "signature": {"parameters": [], "returns": "bool"}}]}]);
    let root_bytes = root.to_string().into_bytes();
    let built = tree(&[("", root), ("crates/provider", provider)]).expect("tree");
    for (profile, file, name) in [
        (Profile::Rust, "lib.rs", "Rust"),
        (Profile::Dart, "lib.dart", "Dart"),
        (Profile::Java, "Lib.java", "Java"),
        (Profile::Kotlin, "Lib.kt", "Kotlin"),
    ] {
        let path = format!("crates/provider/src/{file}");
        let files = [("FILE-lib", path.as_str(), "native.provider", "native")];
        let reply = base_reply(profile, "crates", &files);
        let ingested = archkeel_admission::ingest_typed(reply).expect("reply ingests");
        let settings = Settings::new(
            "native".to_owned(),
            Some(profile.analysis_capabilities()),
            Vec::new(),
        )
        .with_roots(vec!["crates".to_owned()])
        .with_producer(Producer::Trusted)
        .with_contract_source(CONTRACT_PATH, &root_bytes);
        let model =
            crate::tests::derive_model(built.comparison(), &ingested, settings).expect("model");
        let checked = super::check(&model.contract().rules()[0], &model);
        assert_eq!(checked.holds.len(), 1);
        assert_eq!(
            archkeel_model::gap_kind(&checked.holds[0]),
            GapKind::SignatureUnmeasured
        );
        let text = checked.holds[0].to_string();
        assert!(
            text.contains(&format!("{name} signature text not compared")),
            "{text}"
        );
        assert!(!text.contains("Python"), "{text}");
    }
}

fn add_escaped_write(reply: &mut archkeel_facts::envelope::Reply) {
    use archkeel_facts::data::{GapData, ImportData};
    use archkeel_facts::envelope::{Evidence, Target};
    use archkeel_facts::ids::{EvidenceId, FactId, ModuleName, PackageName};
    use archkeel_facts::vocab::{Area, EvidenceClass, RouteWithheld};
    use archkeel_facts::{GapFact, ImportFact, Record, Section};

    let evd_write = EvidenceId::new("EVD-write-render");
    reply.facts.evidence.push(Evidence {
        id: evd_write.clone(),
        file: "src/startup/boot.py".to_owned(),
        line: 2,
        end_line: 2,
        column: 0,
        excerpt: "models.render = bytes".to_owned(),
    });
    let imp_id = FactId::new("IMP-write-render");
    let mut imp = ImportData::module_level("app.startup", "app.billing", PackageName::new("app"));
    imp.symbol = Some("render".to_owned());
    imp.symbols_known = true;
    let imp_rec = Record::fact(
        imp_id.clone(),
        Area::Dependencies,
        "Import app.billing.render".to_owned(),
        vec!["app.startup".to_owned(), "app.billing".to_owned()],
        vec![evd_write.clone()],
        ImportFact::Import(imp),
    );
    if let Some(Section::Imports(rows)) = reply
        .facts
        .sections
        .iter_mut()
        .find(|s| matches!(s, Section::Imports(_)))
    {
        rows.push(imp_rec);
    } else {
        reply.facts.sections.push(Section::Imports(vec![imp_rec]));
    }
    reply.facts.imports.push(Target::Local {
        import_id: imp_id,
        module: ModuleName::new("app.billing"),
        file: "src/billing/mod.py".to_owned(),
        runtime_file: None,
        declaration_file: None,
    });
    let reason = format!(
        "{}: module namespace can change",
        RouteWithheld::EscapedWrite.as_str()
    );
    let gap = Record {
        id: FactId::new("UNKNOWN-write-render"),
        evidence_class: EvidenceClass::Unknown,
        area: Area::Source,
        title: reason.clone(),
        subjects: vec!["app.startup".to_owned()],
        evidence_ids: vec![evd_write],
        fact_ids: Vec::new(),
        data: GapFact::SourceResolutionGap(GapData::at(&reason, "app.startup")),
    };
    reply.facts.coverage.full_scope = false;
    reply.facts.coverage.gaps.push(gap.clone());
    if let Some(Section::Unknowns(rows)) = reply
        .facts
        .sections
        .iter_mut()
        .find(|s| matches!(s, Section::Unknowns(_)))
    {
        rows.push(gap);
    } else {
        reply.facts.sections.push(Section::Unknowns(vec![gap]));
    }
}

fn add_render_symbol(
    reply: &mut archkeel_facts::envelope::Reply,
    param_name: &str,
    binding_static: Option<bool>,
) {
    use archkeel_facts::data::{CallableData, Declared};
    use archkeel_facts::envelope::Evidence;
    use archkeel_facts::ids::{EvidenceId, FactId, ModuleName, PackageName};
    use archkeel_facts::nested::{Parameter, VisibilityDetail};
    use archkeel_facts::type_shape::TypeShape;
    use archkeel_facts::vocab::Area;
    use archkeel_facts::{Record, Section, SymbolFact};

    let evd_def = EvidenceId::new("EVD-def-render");
    reply.facts.evidence.push(Evidence {
        id: evd_def.clone(),
        file: "src/billing/mod.py".to_owned(),
        line: 1,
        end_line: 1,
        column: 0,
        excerpt: format!("def render({param_name}: str) -> str: ..."),
    });
    let text_shape = || TypeShape::Primitive {
        text: "str".to_owned(),
        name: "text".to_owned(),
    };
    let mut fn_data = CallableData::declared(
        Declared {
            module: ModuleName::new("app.billing"),
            package: PackageName::new("app"),
            name: "render".to_owned(),
            qualified_name: "app.billing.render".to_owned(),
            parent: None,
            lexical_parent_id: None,
            unique: true,
            visibility: VisibilityDetail {
                basis: "language".to_owned(),
                kind: "public".to_owned(),
                spelling: "public".to_owned(),
            },
        },
        None,
    );
    fn_data.signature_complete = Some(true);
    fn_data.source_member_binding_static = binding_static;
    fn_data.parameters = vec![Parameter {
        name: param_name.to_owned(),
        kind: "positional".to_owned(),
        annotation: Some("str".to_owned()),
        annotation_evidence_id: None,
        position_evidence_id: None,
        default: None,
        default_known: true,
        omittable: Some(false),
        shape: Some(text_shape()),
    }];
    fn_data.returns = Some("str".to_owned());
    fn_data.returns_shape = Some(text_shape());
    let sym_rec = Record::fact(
        FactId::new("SYM-render"),
        Area::Source,
        "app.billing.render".to_owned(),
        vec!["app.billing.render".to_owned()],
        vec![evd_def],
        SymbolFact::Function(fn_data),
    );
    if let Some(Section::Symbols(rows)) = reply
        .facts
        .sections
        .iter_mut()
        .find(|s| matches!(s, Section::Symbols(_)))
    {
        rows.push(sym_rec);
    } else {
        reply.facts.sections.push(Section::Symbols(vec![sym_rec]));
    }
}

fn eval_write_case(
    param_name: &str,
    with_write: bool,
    binding_static: Option<bool>,
) -> (crate::Conformity, Vec<Vec<String>>, Vec<String>) {
    use archkeel_contract::testing::{node, tree};
    use archkeel_facts::envelope::Profile;
    use archkeel_model::{Producer, Settings};
    use serde_json::json;

    use crate::evidence_scope_tests::{base_reply, CONTRACT_PATH};
    use crate::rule_kind_tests::rule;

    let mut root = node("sys");
    root["rules"] = json!([rule("SIG", "signature_conformity", json!({}))]);
    let mut provider = node("provider");
    provider["provides"] = json!([{
        "id": "api",
        "operations": [{
            "name": "render",
            "binding": "app.billing:render",
            "signature": {"parameters": [{"name": "wanted", "type": "text"}], "returns": "text"}
        }]
    }]);
    let root_bytes = root.to_string().into_bytes();
    let built = tree(&[
        ("", root),
        ("src/billing", provider),
        ("src/startup", node("caller")),
    ])
    .expect("tree");
    let mut reply = base_reply(
        Profile::Python,
        "src",
        &[
            ("FILE-bill", "src/billing/mod.py", "app.billing", "app"),
            ("FILE-boot", "src/startup/boot.py", "app.startup", "app"),
        ],
    );
    add_render_symbol(&mut reply, param_name, binding_static);
    if with_write {
        add_escaped_write(&mut reply);
    }
    let ingested = archkeel_admission::ingest_typed(reply).expect("reply ingests");
    let settings = Settings::new(
        "app".to_owned(),
        Some(Profile::Python.analysis_capabilities()),
        Vec::new(),
    )
    .with_roots(vec!["src".to_owned()])
    .with_producer(Producer::Trusted)
    .with_contract_source(CONTRACT_PATH, &root_bytes);
    let graph = archkeel_model::Graph::derive_for(
        &ingested,
        settings,
        &archkeel_model::Needs::from_reasons([archkeel_model::Need::SignatureConformity]),
        archkeel_model::TrojanHorses::default(),
    )
    .expect("graph");
    let model = archkeel_model::Model::of_directories(built.comparison(), graph, None)
        .map_err(|r| r.1)
        .expect("model");
    let rule = &model.contract().rules()[0];
    let checked = super::check(rule, &model);
    let violations = checked
        .violations
        .iter()
        .map(|v| match v {
            crate::violation::Violation::SignatureMismatch(m) => m.evidence.clone(),
            _ => Vec::new(),
        })
        .collect();
    let holds = checked.holds.iter().map(ToString::to_string).collect();
    let status = crate::decide::decide(
        Ok(&model),
        rule,
        checked,
        None,
        None,
        &Default::default(),
        Default::default(),
    )
    .result()
    .conformity();
    (status, violations, holds)
}

#[test]
fn cross_module_write_preserves_signature_mismatch_and_holds_match() {
    use crate::Conformity;

    assert_eq!(
        eval_write_case("wanted", false, None),
        (Conformity::Pass, Vec::new(), Vec::new())
    );

    let (fail_status, fail_v, fail_h) = eval_write_case("actual", false, None);
    assert_eq!(fail_status, Conformity::Fail);
    assert_eq!(fail_v, vec![vec!["EVD-def-render".to_owned()]]);
    assert!(fail_h.is_empty());

    let (unk_status, unk_v, unk_h) = eval_write_case("wanted", true, None);
    assert_eq!(unk_status, Conformity::Unknown);
    assert!(unk_v.is_empty());
    assert!(unk_h
        .iter()
        .any(|h| h.contains("not_sole") && h.contains("EVD-write-render")));

    let (both_status, both_v, both_h) = eval_write_case("actual", true, None);
    assert_eq!(both_status, Conformity::Fail);
    assert_eq!(both_v, vec![vec!["EVD-def-render".to_owned()]]);
    assert!(both_h
        .iter()
        .any(|h| h.contains("not_sole") && h.contains("EVD-write-render")));

    // Replaced owner (`member_binding_static == Some(false)`, AD-3981) stays UNKNOWN even on mismatch + write.
    let (dyn_status, dyn_v, dyn_h) = eval_write_case("actual", true, Some(false));
    assert_eq!(dyn_status, Conformity::Unknown);
    assert!(dyn_v.is_empty());
    assert!(dyn_h
        .iter()
        .any(|h| h.contains("not_sole") && h.contains("EVD-write-render")));
}
