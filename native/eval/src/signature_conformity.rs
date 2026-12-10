// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! `signature_conformity`: the declared signature of an operation agrees with the signature text that
//! the collector measured. Eval compares the written text. It does not prove run-time types.

use archkeel_contract::{DeclaredSignature, ModifierKind, ParameterKind};
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::reason::GapKind;
use archkeel_model::{
    Graph, Hygiene, Model, Reason, RelatedSignature, SignatureRelation, SymbolEntity,
    SymbolReceiver, SymbolSignature,
};

use crate::signature_annotation::{compare_for, text, Compared, Language, MismatchedSignature};
use crate::violation::{Check, Violation};

/// What one comparison found.
#[derive(Default)]
struct Found {
    differences: Vec<(String, String, String)>,
    unmeasured: Vec<String>,
}

impl Found {
    fn differ(&mut self, place: &str, declared: String, observed: &str) {
        self.differences
            .push((place.to_owned(), declared, observed.to_owned()));
    }
}

pub(crate) fn check(id: &str, model: &Model) -> Check {
    let declared = model.declared_signatures();
    let mut check = Check::default();
    for related in model.related_signatures(declared) {
        let language = binding_language(model, related.declared.binding.as_deref());
        let found = of(&related, language);
        let operation = &related.declared.operation;
        let evidence = match &related.relation {
            SignatureRelation::Matched(entity) | SignatureRelation::ObservedIncomplete(entity) => {
                entity.evidence.clone()
            }
            SignatureRelation::NoObserved { evidence, .. } => evidence.clone(),
            _ => Vec::new(),
        };
        for (place, declared, observed) in found.differences {
            check.violations.push(Violation::SignatureMismatch(Box::new(
                MismatchedSignature {
                    id: stable_id(
                        "VIO",
                        &[
                            Part::Text(id),
                            Part::Text(&related.declared.component),
                            Part::Text(operation),
                            Part::Text(&place),
                        ],
                    ),
                    rule: id.to_owned(),
                    component: related.declared.component.clone(),
                    operation: operation.clone(),
                    binding: related.declared.binding.clone(),
                    place,
                    declared,
                    observed,
                    evidence: evidence.clone(),
                },
            )));
        }
        if !found.unmeasured.is_empty() {
            let prefix = unmeasured_prefix(model, related.declared.binding.as_deref());
            let detail = format!(
                "{prefix} for {}.{operation}: {} (errors are not compared)",
                related.declared.component,
                found.unmeasured.join("; ")
            );
            check.holds.push(Reason::Hygiene(Hygiene::keyed(
                GapKind::SignatureUnmeasured,
                detail,
                &related.declared.component,
                vec![operation.clone()],
            )));
        }
    }
    check
}

fn binding_module<'a>(graph: &'a Graph, binding: &str) -> Option<&'a str> {
    let left = binding.split(':').next()?;
    if let Some((_, module)) = graph.module_rows().find(|(_, row)| row.name() == left) {
        return Some(module.name());
    }
    graph
        .module_rows()
        .map(|(_, row)| row.name())
        .filter(|name| left.strip_prefix(name).is_some_and(|r| r.starts_with('.')))
        .max_by_key(|name| name.len())
}

fn binding_analysis<'a>(
    model: &'a Model,
    binding: Option<&str>,
) -> Option<&'a archkeel_facts::profile_traits::AnalysisCapabilities> {
    binding
        .and_then(|value| binding_module(model.graph(), value))
        .and_then(|module| model.graph().analysis_of(module))
        .or_else(|| {
            let all = model.graph().evidence_all();
            let first = all.first()?.observed().analysis();
            all.iter()
                .all(|graph| graph.observed().analysis().language == first.language)
                .then_some(first)
        })
}

fn binding_language(model: &Model, binding: Option<&str>) -> Option<Language> {
    match binding_analysis(model, binding)?.language {
        "python" => Some(Language::Python),
        "rust" => Some(Language::Rust),
        _ => None,
    }
}

fn unmeasured_prefix(model: &Model, binding: Option<&str>) -> String {
    match binding_analysis(model, binding).map(|analysis| analysis.display_name) {
        Some(name) => format!("{name} signature text not compared"),
        None => "Signature text not compared".to_owned(),
    }
}

fn of(related: &RelatedSignature<'_>, language: Option<Language>) -> Found {
    let mut found = Found::default();
    match &related.relation {
        SignatureRelation::BindingMissing => found.unmeasured.push("binding missing".to_owned()),
        SignatureRelation::NoSymbolTable => found
            .unmeasured
            .push("the collector states no signature evidence for this language".to_owned()),
        SignatureRelation::NoObserved {
            complete_coverage: true,
            ..
        } => found.differ("definition", "defined".to_owned(), "missing"),
        SignatureRelation::NoObserved {
            complete_coverage: false,
            ..
        } => found
            .unmeasured
            .push("no observed definition has the binding".to_owned()),
        SignatureRelation::Ambiguous(_) => found
            .unmeasured
            .push("the binding names several definitions".to_owned()),
        SignatureRelation::ObservedIncomplete(_) => found
            .unmeasured
            .push("the collector did not read the whole signature".to_owned()),
        SignatureRelation::Matched(entity) => match (&entity.signature, language) {
            (Some(observed), Some(lang)) => {
                compare_signature(lang, related.declared, entity, observed, &mut found)
            }
            (Some(_), None) => found
                .unmeasured
                .push("signature comparison not supported for this language".to_owned()),
            (None, _) => found
                .unmeasured
                .push("the collector did not read the whole signature".to_owned()),
        },
    }
    found
}

fn compare_signature(
    language: Language,
    declared: &DeclaredSignature,
    entity: &SymbolEntity,
    observed: &SymbolSignature,
    found: &mut Found,
) {
    let is_async = entity.modifiers.contains(&ModifierKind::Async);
    compare_parts(
        language,
        declared,
        is_async,
        &entity.receiver,
        observed,
        found,
    );
}

fn compare_parts(
    language: Language,
    declared: &DeclaredSignature,
    is_async: bool,
    receiver: &SymbolReceiver,
    observed: &SymbolSignature,
    found: &mut Found,
) {
    if declared.is_async != is_async {
        found.differ(
            "async",
            declared.is_async.to_string(),
            &is_async.to_string(),
        );
    }
    // The receiver comes from the measured evidence only (the entity kind and the method kind of the collector).
    match receiver_skip(receiver, observed) {
        None => found.unmeasured.push("receiver not measured".to_owned()),
        Some(skip) => {
            let parameters = &observed.parameters[skip..];
            if parameters.iter().any(|p| {
                matches!(
                    p.kind,
                    ParameterKind::Varargs | ParameterKind::Kwargs | ParameterKind::Unknown
                )
            }) {
                found.unmeasured.push(
                    "annotation form not mapped: *args, **kwargs or a parameter kind that is not read"
                        .to_owned(),
                );
            } else {
                parameters_of(language, declared, parameters, found);
            }
        }
    }
    match (language, observed.returns.as_deref()) {
        // In Rust, an omitted return type on a complete signature is unit `()`, never a missing annotation.
        (Language::Rust, None) => annotation_of(language, "return", &declared.returns, "()", found),
        (_, None) => found
            .unmeasured
            .push("annotation missing: return".to_owned()),
        (_, Some(annotation)) => {
            annotation_of(language, "return", &declared.returns, annotation, found)
        }
    }
}

/// The default of a parameter, as a word for a finding.
fn default_word(has: bool) -> &'static str {
    if has {
        "has a default"
    } else {
        "has no default"
    }
}

/// One parameter: the default and the annotation.
fn parameter_of(
    language: Language,
    declared: &archkeel_contract::DeclaredParameter,
    observed: &archkeel_model::SymbolParam,
    found: &mut Found,
) {
    let place = format!("parameter {}", declared.name);
    let has_default = observed.default.is_some();
    if !observed.default_known {
        found
            .unmeasured
            .push(format!("default not read: {}", declared.name));
    } else if declared.omittable != has_default {
        found.differ(
            &place,
            default_word(declared.omittable).to_owned(),
            default_word(has_default),
        );
    }
    match observed.annotation.as_deref() {
        None => found
            .unmeasured
            .push(format!("annotation missing: {}", declared.name)),
        Some(annotation) => annotation_of(language, &place, &declared.ty, annotation, found),
    }
}

/// How many leading parameters are the receiver, from the measured evidence only. `None`: not measured.
fn receiver_skip(receiver: &SymbolReceiver, observed: &SymbolSignature) -> Option<usize> {
    match receiver {
        SymbolReceiver::None => Some(0),
        SymbolReceiver::Parameter(name) => observed
            .parameters
            .first()
            .filter(|first| &first.name == name)
            .map(|_| 1),
        SymbolReceiver::NotMeasured => None,
    }
}

fn parameters_of(
    language: Language,
    declared: &DeclaredSignature,
    observed: &[archkeel_model::SymbolParam],
    found: &mut Found,
) {
    let want: Vec<&str> = declared
        .parameters
        .iter()
        .map(|p| p.name.as_str())
        .collect();
    let have: Vec<&str> = observed.iter().map(|p| p.name.as_str()).collect();
    if want != have {
        found.differ("parameters", want.join(", "), &have.join(", "));
        return;
    }
    for (declared, observed) in declared.parameters.iter().zip(observed) {
        parameter_of(language, declared, observed, found);
    }
}

fn annotation_of(
    language: Language,
    place: &str,
    declared: &archkeel_contract::DeclaredType,
    annotation: &str,
    found: &mut Found,
) {
    match compare_for(language, declared, annotation) {
        Compared::Same => {}
        Compared::Differ => found.differ(place, text(declared), annotation),
        Compared::Unmapped => found.unmeasured.push(format!(
            "annotation form not mapped: {place} `{annotation}`"
        )),
    }
}

#[cfg(test)]
mod tests {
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
                    kind: ParameterKind::Positional,
                    default: None,
                    default_known: true,
                })
                .collect(),
            returns: None,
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
            binding: Some("app.lib.impl.Service:decide".to_owned()),
            parameters: vec![DeclaredParameter {
                name: "amount".to_owned(),
                ty: DeclaredType::Name("integer".to_owned()),
                omittable: false,
            }],
            returns: DeclaredType::Name("bool".to_owned()),
            is_async: false,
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
                crate::signature_annotation::Language::Python,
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
    fn rust_unmeasured_signature_hold_uses_rust_wording_not_python() {
        use archkeel_contract::testing::{node, tree};
        use archkeel_facts::envelope::Profile;
        use archkeel_model::{Model, Producer, Settings};
        use serde_json::json;

        use crate::evidence_scope_tests::{base_reply, CONTRACT_PATH};
        use crate::rule_kind_tests::rule;

        let mut root = node("sys");
        root["rules"] = json!([rule("SIG", "signature_conformity", json!({}))]);
        let mut provider = node("provider");
        provider["provides"] = json!([{"id": "api", "operations": [{"name": "charge", "binding": "native.provider:charge", "signature": {"parameters": [], "returns": "bool"}}]}]);
        let root_bytes = root.to_string().into_bytes();
        let built = tree(&[("", root), ("crates/provider", provider)]).expect("tree");
        let files = [(
            "FILE-lib",
            "crates/provider/src/lib.rs",
            "native.provider",
            "native",
        )];
        let reply = base_reply(Profile::Rust, "crates", &files);
        let ingested = archkeel_store::ingest_typed(reply).expect("rust reply ingests");
        let settings = Settings::new(
            "native".to_owned(),
            Profile::Rust.as_str().to_owned(),
            Vec::new(),
        )
        .with_roots(vec!["crates".to_owned()])
        .with_producer(Producer::Trusted)
        .with_contract_source(CONTRACT_PATH, &root_bytes);
        let graph = crate::tests::derive_graph(&ingested, settings).expect("graph");
        let model = Model::of_directories(built.comparison(), graph, None)
            .map_err(|r| r.1)
            .expect("model");
        let checked = super::check("SIG", &model);
        assert_eq!(checked.holds.len(), 1);
        let text = checked.holds[0].to_string();
        assert!(text.contains("Rust signature text not compared"), "{text}");
        assert!(!text.contains("Python"), "{text}");
    }

    #[test]
    fn rust_type_annotations_map_deterministically_and_keep_unmapped_forms_unknown() {
        use crate::signature_annotation::{compare_for, Compared as C, Language::Rust};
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
            ("Order", "&'a crate::model::Order"),
        ] {
            ok(n(d), rs);
        }
        ok(DeclaredType::Optional(Box::new(n("text"))), "Option<&str>");
        ok(DeclaredType::List(Box::new(n("integer"))), "Vec<u32>");
        ok(DeclaredType::List(Box::new(n("text"))), "&[String]");
        ok(
            DeclaredType::Tuple(vec![n("bool"), n("text")]),
            "(bool, &str)",
        );
        ok(
            DeclaredType::Map(Box::new(n("text")), Box::new(n("integer"))),
            "std::collections::BTreeMap<String, i32>",
        );
        ok(res.clone(), "Result<Order, Err>");
        assert_eq!(compare_for(Rust, &n("integer"), "String"), C::Differ);
        assert_eq!(compare_for(Rust, &n("Order"), "String"), C::Differ);
        for (d, rs) in [
            (n("text"), "impl Display"),
            (n("Order"), "&dyn Trait"),
            (n("bytes"), "[u8; 32]"),
            (res, "anyhow::Result<Order>"),
        ] {
            assert_eq!(compare_for(Rust, &d, rs), C::Unmapped, "{rs}");
        }
    }
}
