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

    for receiver in [
        SymbolReceiver::NotMeasured,
        SymbolReceiver::Parameter("this".to_owned()),
    ] {
        let mut found = Found::default();
        compare_parts(
            crate::signature_annotation::Dialect {
                language: crate::signature_annotation::Language::Python,
                names: &Default::default(),
            },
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
fn missing_signatures_keep_the_source_language_even_without_a_comparison_dialect() {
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
    for (profile, file, name, dialect) in [
        (Profile::Rust, "lib.rs", "Rust", Some(super::Language::Rust)),
        (Profile::Dart, "lib.dart", "Dart", None),
        (Profile::Java, "Lib.java", "Java", None),
        (Profile::Kotlin, "Lib.kt", "Kotlin", None),
    ] {
        let path = format!("crates/provider/src/{file}");
        let files = [("FILE-lib", path.as_str(), "native.provider", "native")];
        let reply = base_reply(profile, "crates", &files);
        let ingested = archkeel_admission::ingest_typed(reply).expect("reply ingests");
        let settings = Settings::new("native".to_owned(), profile.as_str().to_owned(), Vec::new())
            .with_roots(vec!["crates".to_owned()])
            .with_producer(Producer::Trusted)
            .with_contract_source(CONTRACT_PATH, &root_bytes);
        let model =
            crate::tests::derive_model(built.comparison(), &ingested, settings).expect("model");
        let names = super::Names::of(&model);
        let binding = model.declared_signatures()[0].binding.as_deref();
        assert_eq!(
            super::binding_language(&model, binding, &names).map(|d| d.language),
            dialect
        );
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

#[test]
fn rust_type_annotations_map_deterministically_and_keep_unmapped_forms_unknown() {
    use crate::signature_annotation::{Compared as C, Language::Rust, Written};
    let compare_for = |language, declared: &DeclaredType, text: &str| {
        crate::signature_annotation::compare_for(
            crate::signature_annotation::Dialect {
                language,
                names: &Default::default(),
            },
            declared,
            Written::text(text),
        )
    };
    let n = |s: &str| DeclaredType::Name(s.to_owned());
    let ok = |d, rs| assert_eq!(compare_for(Rust, &d, rs), C::Same, "{rs}");
    let res = DeclaredType::Result(Box::new(n("Order")), Box::new(n("Err")));
    for (d, rs) in [
        ("bool", "bool"),
        ("integer", "i64"),
        ("integer", "usize"),
        ("number", "f64"),
        ("text", "&'a mut str"),
        ("text", "std::string::String"),
        ("bytes", "&[u8]"),
        ("bytes", "Vec<u8>"),
        ("unit", "()"),
    ] {
        ok(n(d), rs);
    }
    ok(DeclaredType::Optional(Box::new(n("text"))), "Option<&str>");
    ok(DeclaredType::List(Box::new(n("integer"))), "Vec<u32>");
    ok(DeclaredType::List(Box::new(n("text"))), "&[String]");
    let set = DeclaredType::Set(Box::new(n("text")));
    ok(set.clone(), "std::collections::HashSet<String>");
    ok(
        DeclaredType::Map(Box::new(n("text")), Box::new(set.clone())),
        "BTreeMap<String, BTreeSet<String>>",
    );
    assert_eq!(compare_for(Rust, &set, "Vec<String>"), C::Differ);
    assert_eq!(compare_for(Rust, &set, "BTreeSet<u32>"), C::Differ);
    assert_eq!(
        compare_for(
            Rust,
            &DeclaredType::List(Box::new(n("text"))),
            "BTreeSet<String>"
        ),
        C::Differ
    );
    for other in [
        "other::BTreeSet<String>",
        "std::other::HashSet<String>",
        "HashSet<String, Custom>",
        "HashSet<'a, String>",
        "BTreeSet<T>",
    ] {
        assert_eq!(compare_for(Rust, &set, other), C::Unmapped, "{other}");
    }
    ok(
        DeclaredType::Tuple(vec![n("bool"), n("text")]),
        "(bool, &str)",
    );
    ok(
        DeclaredType::Map(Box::new(n("text")), Box::new(n("integer"))),
        "std::collections::BTreeMap<String, i32>",
    );
    assert_eq!(compare_for(Rust, &n("integer"), "String"), C::Differ);
    assert_eq!(compare_for(Rust, &n("Order"), "String"), C::Differ);
    for (d, rs) in [
        (n("text"), "impl Display"),
        (n("Order"), "&dyn Trait"),
        (n("bytes"), "[u8; 32]"),
        (res.clone(), "anyhow::Result<Order>"),
    ] {
        assert_eq!(compare_for(Rust, &d, rs), C::Unmapped, "{rs}");
    }
    // #3152: the form is known, but the last name does not prove the type.
    for (d, rs) in [
        (n("Order"), "&'a crate::model::Order"),
        (res, "Result<Order, Err>"),
    ] {
        let found = compare_for(Rust, &d, rs);
        assert!(
            matches!(&found, C::Unproven(cause) if cause.contains("does not prove which `Order` this is")),
            "{rs}: {found:?}"
        );
    }
}
