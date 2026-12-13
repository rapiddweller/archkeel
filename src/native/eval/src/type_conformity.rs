// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Conformity of declared `DataType` (`Record`, `Enumeration`, `Opaque`) and `Constant` specs
//! against measured symbol tables (F2).

use std::collections::{HashMap, HashSet};

use archkeel_contract::{
    DeclaredConstant, DeclaredType, DeclaredTypeKind, DeclaredTypeSpec, EntityKind, VisibilityKind,
};
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::reason::GapKind;
use archkeel_model::{
    Cause, Graph, Hygiene, Model, Reason, SignatureRelation, SymbolEntity, Symbols,
};

#[path = "variant_conformity.rs"]
mod variant_conformity;

use crate::signature_annotation::{compare_for, text, Compared, Language, MismatchedSignature};
use crate::violation::{Check, Violation};

/// What one declaration comparison found.
#[derive(Default)]
pub(super) struct Found {
    pub(super) differences: Vec<(String, String, String)>,
    pub(super) unmeasured: Vec<String>,
}

impl Found {
    pub(super) fn differ(&mut self, place: &str, declared: String, observed: &str) {
        self.differences
            .push((place.to_owned(), declared, observed.to_owned()));
    }
}

pub(super) struct Emit<'a> {
    pub(super) rule: &'a str,
    pub(super) model: &'a Model,
    pub(super) component: &'a str,
    pub(super) item: &'a str,
    pub(super) binding: Option<&'a str>,
    pub(super) relation: &'a SignatureRelation<'a>,
    pub(super) suffix: &'a str,
}

pub(super) fn push_found(emit: Emit<'_>, found: Found, check: &mut Check) {
    let evidence = match emit.relation {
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
                        Part::Text(emit.rule),
                        Part::Text(emit.component),
                        Part::Text(emit.item),
                        Part::Text(&place),
                    ],
                ),
                rule: emit.rule.to_owned(),
                component: emit.component.to_owned(),
                operation: emit.item.to_owned(),
                binding: emit.binding.map(str::to_owned),
                place,
                declared,
                observed,
                evidence: evidence.clone(),
            },
        )));
    }
    if !found.unmeasured.is_empty() {
        let prefix = unmeasured_prefix(emit.model, emit.binding);
        let detail = format!(
            "{prefix} for {}.{}: {}{}",
            emit.component,
            emit.item,
            found.unmeasured.join("; "),
            emit.suffix
        );
        check.holds.push(Reason::Hygiene(Hygiene::keyed(
            GapKind::SignatureUnmeasured,
            detail,
            emit.component,
            vec![emit.item.to_owned()],
        )));
    }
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

pub(super) fn binding_language(model: &Model, binding: Option<&str>) -> Option<Language> {
    match binding_analysis(model, binding)?.language {
        "python" => Some(Language::Python),
        "rust" => Some(Language::Rust),
        "typescript" => Some(Language::TypeScript),
        _ => None,
    }
}

pub(super) fn unmeasured_prefix(model: &Model, binding: Option<&str>) -> String {
    match binding_analysis(model, binding).map(|analysis| analysis.display_name) {
        Some(name) => format!("{name} signature text not compared"),
        None => "Signature text not compared".to_owned(),
    }
}

pub(super) fn check_into(id: &str, model: &Model, check: &mut Check) {
    for spec in model.declared_types() {
        if spec.lifecycle.is_some()
            || (spec.kind == DeclaredTypeKind::Opaque && spec.binding.is_none())
        {
            continue;
        }
        if spec.kind == DeclaredTypeKind::External {
            check.holds.push(
                Cause::Receipt("external type definition is outside the measured source").into(),
            );
            continue;
        }
        let relation = model.related_declaration(spec.binding.as_deref());
        let found = check_type(model, spec, &relation);
        push_found(
            Emit {
                rule: id,
                model,
                component: &spec.component,
                item: &spec.name,
                binding: spec.binding.as_deref(),
                relation: &relation,
                suffix: "",
            },
            found,
            check,
        );
    }
}

pub(super) fn constants(id: &str, model: &Model, check: &mut Check) {
    for constant in model.declared_constants() {
        if constant.lifecycle.is_some() {
            continue;
        }
        let relation = model.related_declaration(constant.binding.as_deref());
        let found = check_constant(model, constant, &relation);
        push_found(
            Emit {
                rule: id,
                model,
                component: &constant.component,
                item: &constant.name,
                binding: constant.binding.as_deref(),
                relation: &relation,
                suffix: "",
            },
            found,
            check,
        );
    }
}

fn check_relation_common<'a>(
    relation: &'a SignatureRelation<'a>,
    found: &mut Found,
) -> Option<&'a SymbolEntity> {
    match relation {
        SignatureRelation::BindingMissing => {
            found.unmeasured.push("binding missing".to_owned());
            None
        }
        SignatureRelation::NoSymbolTable => {
            found
                .unmeasured
                .push("the collector states no signature evidence for this language".to_owned());
            None
        }
        SignatureRelation::NoObserved {
            complete_coverage: true,
            ..
        } => {
            found.differ("definition", "defined".to_owned(), "missing");
            None
        }
        SignatureRelation::NoObserved {
            complete_coverage: false,
            ..
        } => {
            found
                .unmeasured
                .push("no observed definition has the binding".to_owned());
            None
        }
        SignatureRelation::Ambiguous(_) => {
            found
                .unmeasured
                .push("the binding names several definitions".to_owned());
            None
        }
        SignatureRelation::Matched(entity) | SignatureRelation::ObservedIncomplete(entity) => {
            Some(entity)
        }
    }
}

fn check_type(model: &Model, spec: &DeclaredTypeSpec, relation: &SignatureRelation<'_>) -> Found {
    let mut found = Found::default();
    if spec.kind == DeclaredTypeKind::Alias
        && matches!(relation, SignatureRelation::NoObserved { .. })
    {
        found
            .unmeasured
            .push("the alias binding is unresolved".to_owned());
        return found;
    }
    let Some(entity) = check_relation_common(relation, &mut found) else {
        return found;
    };
    let Some(language) = binding_language(model, spec.binding.as_deref()) else {
        found
            .unmeasured
            .push("declaration comparison not supported for this language".to_owned());
        return found;
    };
    let Some(symbols) = spec
        .binding
        .as_deref()
        .and_then(|binding| model.declaration_symbols(binding))
    else {
        found
            .unmeasured
            .push("the collector states no signature evidence for this language".to_owned());
        return found;
    };

    match spec.kind {
        DeclaredTypeKind::External => found
            .unmeasured
            .push("external type has no local definition".to_owned()),
        DeclaredTypeKind::Alias => {
            match crate::crossing::binding_kind(relation, EntityKind::TypeAlias) {
                Some(true) => {}
                Some(false) => found.differ(
                    "kind",
                    "type_alias".to_owned(),
                    entity_kind_label(entity.kind),
                ),
                None => found
                    .unmeasured
                    .push("the alias binding is unresolved".to_owned()),
            }
        }
        DeclaredTypeKind::Opaque => check_opaque(entity, symbols, &mut found),
        DeclaredTypeKind::Record => check_record(language, spec, entity, symbols, &mut found),
        DeclaredTypeKind::Enumeration => {
            let outcome =
                variant_conformity::check_enum_variants(language, &spec.variants, entity, symbols);
            found.differences.extend(outcome.differences);
            found.unmeasured.extend(outcome.unmeasured);
        }
    }
    found
}

fn check_opaque(entity: &SymbolEntity, symbols: &Symbols, found: &mut Found) {
    if !matches!(
        entity.kind,
        EntityKind::Class | EntityKind::Enum | EntityKind::Interface | EntityKind::Mixin
    ) {
        found
            .unmeasured
            .push("opaque field inventory not measured for this symbol kind".to_owned());
        return;
    }
    if let Err(why) = symbols.check_member_inventory(&entity.id, &[EntityKind::Attribute]) {
        found.unmeasured.push(why);
        return;
    }
    for attr in direct_children(symbols, &entity.id, EntityKind::Attribute) {
        match attr.visibility.kind {
            VisibilityKind::Public => found.differ(
                &format!("field {}", short_name(&attr.name)),
                "opaque (no public fields)".to_owned(),
                "public",
            ),
            VisibilityKind::Unknown => found.unmeasured.push(format!(
                "field visibility not measured: {}",
                short_name(&attr.name)
            )),
            VisibilityKind::Private | VisibilityKind::Package | VisibilityKind::Protected => {}
        }
    }
}

fn check_record(
    language: Language,
    spec: &DeclaredTypeSpec,
    entity: &SymbolEntity,
    symbols: &Symbols,
    found: &mut Found,
) {
    if entity.kind == EntityKind::Enum {
        found.differ("kind", "record".to_owned(), "enumeration");
        return;
    }
    if !matches!(
        entity.kind,
        EntityKind::Class | EntityKind::Interface | EntityKind::Mixin
    ) {
        found
            .unmeasured
            .push("record field inventory not measured for this symbol kind".to_owned());
        return;
    }
    if let Err(why) = symbols.check_member_inventory(&entity.id, &[EntityKind::Attribute]) {
        found.unmeasured.push(why);
        return;
    }
    let attrs = direct_children(symbols, &entity.id, EntityKind::Attribute);
    let by_name: HashMap<&str, &SymbolEntity> = attrs
        .iter()
        .map(|attr| (short_name(&attr.name), *attr))
        .collect();
    let mut declared_names = HashSet::new();
    for field in &spec.fields {
        declared_names.insert(field.name.as_str());
        let place = format!("field {}", field.name);
        let Some(observed) = by_name.get(field.name.as_str()).copied() else {
            found.differ(&place, text(&field.ty), "missing");
            continue;
        };
        match observed.visibility.kind {
            VisibilityKind::Public => match observed.annotation.as_deref() {
                None => found
                    .unmeasured
                    .push(format!("annotation missing: {place}")),
                Some(ann) => compare_text(language, &place, &field.ty, ann, found),
            },
            VisibilityKind::Unknown => found
                .unmeasured
                .push(format!("field visibility not measured: {}", field.name)),
            vis => found.differ(&place, "public".to_owned(), visibility_label(vis)),
        }
    }
    for attr in attrs {
        let name = short_name(&attr.name);
        if declared_names.contains(name) {
            continue;
        }
        match attr.visibility.kind {
            VisibilityKind::Public => found.differ(
                &format!("field {name}"),
                "absent".to_owned(),
                attr.annotation.as_deref().unwrap_or("public"),
            ),
            VisibilityKind::Unknown => found
                .unmeasured
                .push(format!("field visibility not measured: {name}")),
            VisibilityKind::Private | VisibilityKind::Package | VisibilityKind::Protected => {}
        }
    }
}

fn check_constant(
    model: &Model,
    constant: &DeclaredConstant,
    relation: &SignatureRelation<'_>,
) -> Found {
    let mut found = Found::default();
    let Some(entity) = check_relation_common(relation, &mut found) else {
        return found;
    };
    let Some(language) = binding_language(model, constant.binding.as_deref()) else {
        found
            .unmeasured
            .push("declaration comparison not supported for this language".to_owned());
        return found;
    };
    if crate::crossing::binding_kind(relation, EntityKind::Constant).is_none() {
        found
            .unmeasured
            .push("constant kind not measured".to_owned());
        return found;
    }
    if entity.kind != EntityKind::Constant {
        found.differ(
            "kind",
            "constant".to_owned(),
            entity_kind_label(entity.kind),
        );
        return found;
    }
    match entity.annotation.as_deref().or_else(|| {
        use archkeel_facts::nullable::Literal;
        match (language, entity.literal.as_ref()?) {
            (Language::Python, Literal::Bool(_)) => Some("bool"),
            (Language::Python, Literal::Integer(_)) => Some("int"),
            (Language::Python, Literal::Float(_)) => Some("float"),
            (Language::Python, Literal::Text(_)) => Some("str"),
            _ => None,
        }
    }) {
        None => found
            .unmeasured
            .push("annotation missing: constant".to_owned()),
        Some(ann) => compare_text(language, "type", &constant.ty, ann, &mut found),
    }
    found
}

fn compare_text(
    language: Language,
    place: &str,
    declared: &DeclaredType,
    observed: &str,
    found: &mut Found,
) {
    match compare_for(language, declared, observed) {
        Compared::Same => {}
        Compared::Differ => found.differ(place, text(declared), observed),
        Compared::Unmapped => found
            .unmeasured
            .push(format!("annotation form not mapped: {observed}")),
    }
}

fn direct_children<'a>(
    symbols: &'a Symbols,
    owner_id: &str,
    kind: EntityKind,
) -> Vec<&'a SymbolEntity> {
    symbols
        .entities()
        .iter()
        .filter(|e| e.parent.as_deref() == Some(owner_id) && e.kind == kind)
        .collect()
}

fn short_name(qualified: &str) -> &str {
    qualified.rsplit('.').next().unwrap_or(qualified)
}

fn visibility_label(kind: VisibilityKind) -> &'static str {
    match kind {
        VisibilityKind::Public => "public",
        VisibilityKind::Package => "package",
        VisibilityKind::Private => "private",
        VisibilityKind::Protected => "protected",
        VisibilityKind::Unknown => "unknown",
    }
}

fn entity_kind_label(kind: EntityKind) -> &'static str {
    match kind {
        EntityKind::Class => "record",
        EntityKind::Enum => "enumeration",
        EntityKind::Function => "function",
        EntityKind::Method => "method",
        EntityKind::Constant => "constant",
        EntityKind::TypeAlias => "type_alias",
        _ => "other",
    }
}
