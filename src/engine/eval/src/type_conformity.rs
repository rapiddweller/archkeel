// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Conformity of declared `DataType` (`Record`, `Enumeration`, `Opaque`) and `Constant` specs
//! against measured symbol tables (F2).

use std::collections::{HashMap, HashSet};

use archkeel_contract::{
    DeclaredConstant, DeclaredTypeKind, DeclaredTypeSpec, EntityKind, VisibilityKind,
};
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::reason::GapKind;
use archkeel_model::{
    Cause, Graph, Hygiene, Model, Reason, SignatureRelation, SymbolEntity, Symbols,
};

#[path = "variant_conformity.rs"]
mod variant_conformity;

use crate::signature_annotation::{
    annotation_of, short_name, text, Found, Language, MismatchedSignature,
};
use crate::violation::{Check, Violation};

pub(super) struct Emit<'a> {
    pub(super) rule: &'a str,
    pub(super) model: &'a Model,
    pub(super) component: &'a str,
    pub(super) item: &'a str,
    pub(super) declaration: &'a str,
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
                        Part::Text(emit.declaration),
                        Part::Text(&place),
                    ],
                ),
                rule: emit.rule.to_owned(),
                component: emit.component.to_owned(),
                operation: emit.item.to_owned(),
                declaration: emit.declaration.to_owned(),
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
            vec![emit.declaration.to_owned()],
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

pub(super) fn check_into(id: &str, model: &Model, written: bool, check: &mut Check) {
    for spec in model.declared_types() {
        if spec.lifecycle.is_some()
            || (!spec.checks_members()
                && (!written || (spec.kind == DeclaredTypeKind::Opaque && spec.binding.is_none())))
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
        push_found(
            Emit {
                rule: id,
                model,
                component: &spec.component,
                item: &spec.name,
                declaration: &format!("types.{}", spec.name),
                binding: spec.binding.as_deref(),
                relation: &relation,
                suffix: "",
            },
            check_type(model, spec, &relation, written),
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
        push_found(
            Emit {
                rule: id,
                model,
                component: &constant.component,
                item: &constant.name,
                declaration: &format!("constants.{}", constant.name),
                binding: constant.binding.as_deref(),
                relation: &relation,
                suffix: "",
            },
            check_constant(model, constant, &relation),
            check,
        );
    }
}

pub(super) fn check_relation_common<'a>(
    relation: &'a SignatureRelation<'a>,
    found: &mut Found,
) -> Option<&'a SymbolEntity> {
    let why = match relation {
        SignatureRelation::UnprovenBinding {
            cause,
            builds,
            evidence,
        } => {
            let cause = cause.as_str();
            let builds = builds.join(", ");
            let evidence = evidence.join(", ");
            let detail = format!("{cause}: builds [{builds}], evidence [{evidence}]");
            found.unmeasured.push(detail);
            return None;
        }
        SignatureRelation::BindingMissing => "binding missing",
        SignatureRelation::NoSymbolTable => "the collector states no signature evidence",
        SignatureRelation::NoObserved {
            complete_coverage: true,
            ..
        } => {
            found.differ("definition", "defined".to_owned(), "missing");
            return None;
        }
        SignatureRelation::NoObserved {
            complete_coverage: false,
            ..
        } => "no observed definition has the binding",
        SignatureRelation::Ambiguous(_) => "the binding names several definitions",
        SignatureRelation::ObservedIncomplete(_) => {
            "the collector did not read the whole signature"
        }
        SignatureRelation::Matched(entity) if entity.member_binding_static == Some(false) => {
            "the method binding can change"
        }
        SignatureRelation::Matched(entity) => return Some(entity),
    };
    found.unmeasured.push(why.to_owned());
    None
}

fn check_methods(methods: &[String], entity: &SymbolEntity, symbols: &Symbols, found: &mut Found) {
    for method in methods {
        let name = format!("{}.{}", entity.name, method);
        let mut matches = symbols.definitions(&name);
        match (matches.next(), matches.next()) {
            (Some(member), None)
                if member.kind == EntityKind::Method
                    && !member.conditional
                    && member.member_binding_static == Some(true) => {}
            (None, _) => match symbols.check_member_inventory(&entity.id, &[EntityKind::Method]) {
                Ok(()) => {
                    found.differ(&format!("method {method}"), "defined".to_owned(), "missing")
                }
                Err(why) => found.unmeasured.push(format!("method {method}: {why}")),
            },
            _ => found
                .unmeasured
                .push(format!("method {method} is not uniquely measured")),
        }
    }
}

fn check_type(
    model: &Model,
    spec: &DeclaredTypeSpec,
    relation: &SignatureRelation<'_>,
    written: bool,
) -> Found {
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
    let binding = spec.binding.as_deref();
    let Some(symbols) = binding.and_then(|name| model.declaration_symbols(name)) else {
        found
            .unmeasured
            .push("the collector states no signature evidence for this language".to_owned());
        return found;
    };

    check_methods(&spec.methods, entity, symbols, &mut found);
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
        DeclaredTypeKind::Opaque if written => check_opaque(entity, symbols, &mut found),
        DeclaredTypeKind::Opaque => {}
        // A projection drops the field-shape commitment, not the record-kind commitment.
        DeclaredTypeKind::Projection => {
            record_kind_holds(entity, &mut found);
        }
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

fn record_kind_holds(entity: &SymbolEntity, found: &mut Found) -> bool {
    if entity.kind == EntityKind::Enum {
        found.differ("kind", "record".to_owned(), "enumeration");
        return false;
    }
    if !matches!(
        entity.kind,
        EntityKind::Class | EntityKind::Interface | EntityKind::Mixin
    ) {
        found
            .unmeasured
            .push("record field inventory not measured for this symbol kind".to_owned());
        return false;
    }
    true
}

fn check_record(
    language: Language,
    spec: &DeclaredTypeSpec,
    entity: &SymbolEntity,
    symbols: &Symbols,
    found: &mut Found,
) {
    if !record_kind_holds(entity, found) {
        return;
    }
    let inventory = symbols.check_member_inventory(&entity.id, &[EntityKind::Attribute]);
    let complete = inventory.is_ok();
    found.unmeasured.extend(inventory.err());
    let attrs = direct_children(symbols, &entity.id, EntityKind::Attribute);
    if attrs
        .iter()
        .any(|field| field.member_binding_static == Some(false))
    {
        found
            .unmeasured
            .push("the field owner can change".to_owned());
        return;
    }
    let by_name: HashMap<&str, &SymbolEntity> = attrs
        .iter()
        .map(|attr| (short_name(&attr.name), *attr))
        .collect();
    let mut declared_names = HashSet::new();
    for field in &spec.fields {
        declared_names.insert(field.name.as_str());
        let place = format!("field {}", field.name);
        let Some(observed) = by_name.get(field.name.as_str()).copied() else {
            if complete {
                found.differ(&place, text(&field.ty), "missing");
            }
            continue;
        };
        match observed.visibility.kind {
            VisibilityKind::Public => match observed.annotation.as_deref() {
                None => found
                    .unmeasured
                    .push(format!("annotation missing: {place}")),
                Some(ann) => annotation_of(language, &place, &field.ty, ann, found),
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
    match entity
        .annotation
        .as_deref()
        .or(entity.literal_type.as_deref())
    {
        None => found
            .unmeasured
            .push("annotation missing: constant".to_owned()),
        Some(ann) => annotation_of(language, "type", &constant.ty, ann, &mut found),
    }
    found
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
