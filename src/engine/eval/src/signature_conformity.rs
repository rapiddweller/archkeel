// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! `signature_conformity`: the declared signature of an operation agrees with the signature text that
//! the collector measured. Eval compares the written text. It does not prove run-time types.

use archkeel_contract::{DeclaredSignature, ModifierKind, ParameterKind};
use archkeel_model::{Model, RelatedSignature, SymbolEntity, SymbolReceiver, SymbolSignature};

use crate::signature_annotation::{
    annotation_of, record_comparison, Dialect, Found, Language, Written,
};
use crate::type_names::Names;
use crate::violation::Check;

#[path = "type_conformity.rs"]
mod type_conformity;

use type_conformity::{binding_language, push_found, Emit};

pub(crate) fn check(rule: &archkeel_contract::Rule, model: &Model) -> Check {
    let id = archkeel_contract::head_of(rule).id().as_text();
    let written = model.contract().rules().contains(rule);
    let declared = model.declared_signatures();
    let mut check = Check::default();
    let names = Names::of(model);
    type_conformity::constants(id, model, &names, &mut check);
    type_conformity::check_into(id, model, &names, written, &mut check);
    for related in model.related_signatures(declared) {
        let language = binding_language(model, related.declared.binding.as_deref(), &names);
        let found = of(&related, language);
        push_found(
            Emit {
                rule: id,
                model,
                component: &related.declared.component,
                item: &related.declared.operation,
                declaration: &related.declared.declaration,
                binding: related.declared.binding.as_deref(),
                relation: &related.relation,
                suffix: " (errors are not compared)",
            },
            found,
            &mut check,
        );
    }
    check
}

fn of(related: &RelatedSignature<'_>, language: Option<Dialect<'_>>) -> Found {
    let mut found = Found::default();
    if let Some(entity) = type_conformity::check_relation_common(&related.relation, &mut found) {
        match (&entity.signature, language) {
            (Some(observed), Some(lang)) => {
                compare_signature(lang, related.declared, entity, observed, &mut found)
            }
            (Some(_), None) => found
                .unmeasured
                .push("signature comparison not supported for this language".to_owned()),
            (None, _) => found
                .unmeasured
                .push("the collector did not read the whole signature".to_owned()),
        }
    }
    found
}

fn compare_signature(
    language: Dialect<'_>,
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
    language: Dialect<'_>,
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
    match receiver_skip_for(language.language, receiver, observed) {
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
    match (language.language, observed.returns.as_deref()) {
        // In Rust, an omitted return type on a complete signature is unit `()`, never a missing annotation.
        (Language::Rust, None) => annotation_of(
            language,
            "return",
            &declared.returns,
            Written::text("()"),
            found,
        ),
        (Language::TypeScript, Some(annotation)) if declared.is_async && is_async => {
            let result = observed.returns_shape.as_ref().map_or(
                crate::annotation_core::Compared::Unmapped,
                |shape| {
                    crate::signature_annotation::ts::compare_async_return(
                        &declared.returns,
                        shape,
                        language.names,
                    )
                },
            );
            record_comparison("return", &declared.returns, annotation, result, found);
        }
        (_, None) => found
            .unmeasured
            .push("annotation missing: return".to_owned()),
        (_, Some(text)) => {
            let written = Written {
                text,
                shape: observed.returns_shape.as_ref(),
            };
            annotation_of(language, "return", &declared.returns, written, found);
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
    language: Dialect<'_>,
    declared: &archkeel_contract::DeclaredParameter,
    observed: &archkeel_model::SymbolParam,
    found: &mut Found,
) {
    let place = format!("parameter {}", declared.name);
    // Marker 6 has no field for a restricted calling convention.
    if language.language == Language::Python {
        let restricted = match observed.kind {
            ParameterKind::KeywordOnly => Some("keyword_only"),
            ParameterKind::PositionalOnly => Some("positional_only"),
            _ => None,
        };
        if let Some(kind) = restricted {
            found
                .unmeasured
                .push(format!("{place}: {kind} is not expressible in marker 6"));
        }
    }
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
        Some(text) => {
            let written = Written {
                text,
                shape: observed.shape.as_ref(),
            };
            annotation_of(language, &place, &declared.ty, written, found);
        }
    }
}

/// How many leading parameters are the receiver, from the measured evidence only. `None`: not measured.
fn receiver_skip_for(
    language: Language,
    receiver: &SymbolReceiver,
    observed: &SymbolSignature,
) -> Option<usize> {
    match (language, receiver) {
        // TypeScript instance methods and constructors use an implicit `this` receiver unless an
        // explicit `this: Type` leading parameter is written in the signature.
        (Language::TypeScript, SymbolReceiver::Parameter(name)) if name == "this" => {
            let explicit = observed
                .parameters
                .first()
                .is_some_and(|first| first.name == "this");
            Some(usize::from(explicit))
        }
        _ => receiver_skip(receiver, observed),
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
    language: Dialect<'_>,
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

#[cfg(test)]
#[path = "../tests/unit/signature_conformity_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/unit/type_conformity_tests.rs"]
mod type_tests;
