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
