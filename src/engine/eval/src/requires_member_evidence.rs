// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Whether a profile can decide who reads the members of a type, and which contract needs it.

use archkeel_contract::{Component, DeclaredTypeKind};
use archkeel_facts::language::Language;
use archkeel_model::{Graph, MissingSymbols, Model};

/// Why nobody checked the member reads of a profile. Written doors decide them from compiler facts.
pub(super) fn unread(graph: &Graph, missing: MissingSymbols<'_>) -> Option<String> {
    let language = graph.observed().analysis().language.display_name();
    graph.written_doors().is_none().then(|| {
        format!(
            "the member reads of the {language} code were not checked: {missing}; \
             review these reads by hand"
        )
    })
}

/// As `unread`, for a contract that asks for the reads without a grant with `uses`.
pub(crate) fn unread_restriction(graph: &Graph, missing: MissingSymbols<'_>) -> Option<String> {
    match missing {
        // Known wrong PASS (#3220): a forbidden read in TypeScript code stays silent.
        MissingSymbols::NoMemberReads(Language::TypeScript) => None,
        MissingSymbols::NoMemberReads(_)
        | MissingSymbols::NotCollected(_)
        | MissingSymbols::NotRequested
        | MissingSymbols::Refused(_) => unread(graph, missing),
    }
}

/// True when a component of the profile can break a member restriction of another one. The reader
/// needs no grant: a value can reach it through a third component. A read cannot cross profiles:
/// only Java and Kotlin share a compiler, and Kotlin refuses the rule `complete_requires`.
pub(super) fn restricts_members(model: &Model, graph: &Graph) -> bool {
    let here: Vec<_> = model
        .component_rows()
        .filter(|c| crate::profiles::component_in_evidence(model, c, graph))
        .collect();
    here.len() > 1
        && here
            .iter()
            .any(|owner| names_signature_type(owner) || restricts_own_member(model, graph, owner))
}

/// True when a grant of `source` leads to a restricted member, so an access without a known target
/// can reach it.
pub(super) fn can_reach_restriction(model: &Model, graph: &Graph, source: &Component) -> bool {
    names_signature_type(source)
        || source.requires().iter().flatten().any(|grant| {
            model
                .component(grant.component().as_text())
                .and_then(|id| model.component_by_id(id))
                .is_some_and(|owner| restricts_own_member(model, graph, owner))
        })
}

/// A granted signature names a type, but grants none of its members.
fn names_signature_type(source: &Component) -> bool {
    let mut grants = source.requires().iter().flatten();
    grants.any(|grant| !grant.type_bindings().is_empty())
}

fn restricts_own_member(model: &Model, graph: &Graph, owner: &Component) -> bool {
    let label = owner.label().as_text();
    let mut planned = owner.planned().iter().flatten();
    planned.any(|item| planned_method(graph, item.as_text()))
        || model.declared_types().iter().any(|ty| {
            ty.component == label
                && ty.lifecycle.is_none()
                && ty.binding.is_some()
                && matches!(
                    ty.kind,
                    DeclaredTypeKind::Opaque | DeclaredTypeKind::Projection
                )
        })
}

/// A planned item inside a type of a scanned module (`module.Type:method`), not a module item.
fn planned_method(graph: &Graph, item: &str) -> bool {
    let owner = item.split_once(':').map_or("", |(owner, _)| owner);
    let mut inside = false;
    for (_, module) in graph.module_rows() {
        match owner.strip_prefix(module.name()) {
            Some("") => return false,
            Some(rest) => inside |= rest.starts_with('.'),
            None => {}
        }
    }
    inside
}
