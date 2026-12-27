// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Whether a profile can decide who reads the members of a type, and which contract needs it.

use std::collections::HashSet;

use archkeel_contract::{
    Component, DeclaredTypeKind, EntityKind, RelationshipKind, ResolutionKind,
};
use archkeel_model::{owner_of, Graph, MissingSymbols, Model, SymbolEdge, SymbolEntity, Symbols};

use super::audit::entity_owner;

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
        // Known wrong PASS (#3220): no collected fact states these reads, so they stay silent.
        MissingSymbols::NoMemberReads(_) if !graph.observed().analysis().written_sites_required => {
            None
        }
        MissingSymbols::NoMemberReads(_)
        | MissingSymbols::NotCollected(_)
        | MissingSymbols::NotRequested
        | MissingSymbols::Refused(_) => unread(graph, missing),
    }
}

/// True when a component of the profile can break a member restriction. The reader owns a module of
/// the profile, but needs no grant: a value can reach it through a third component. A read cannot
/// cross profiles: only Java and Kotlin share a compiler, and Kotlin refuses `complete_requires`.
pub(super) fn restricts_members(model: &Model, graph: &Graph) -> bool {
    let readers: HashSet<_> = graph
        .module_rows()
        .filter_map(|(_, module)| owner_of(model, module.name()))
        .collect();
    model.component_entries().any(|(id, component)| {
        crate::profiles::component_in_evidence(model, component, graph)
            && (names_signature_type(component) && readers.contains(&id)
                || restricts_own_member(model, graph, component)
                    && readers.iter().any(|reader| *reader != id))
    })
}

/// AD-4555: the consumer has no grant with `uses`, but its grants lead to a restricted member.
/// The call facts do not say if the code calls a member or a plain name.
fn unknown_receiver(edge: &SymbolEdge) -> &'static str {
    match edge.kind {
        RelationshipKind::Calls => {
            "a call without a known target can reach a restricted member; \
             for a call of a member, write the type of its value; review any other call by hand"
        }
        _ => {
            "an access without a known target can reach a restricted member; \
             write the type of the value that the code reads from"
        }
    }
}

/// AD-4522: the analyzer names the member, but the scan has no declaration of it.
const UNRECORDED_MEMBER: &str = "the scan has no record of the member that the code reads; \
     review this read by hand";

/// AD-4112: the analyzer does not know each class of the value.
const OPEN_CLASSES: &str = "the classes of the value are not completely known, and a restricted \
     class declares this member; write the type of the value";

/// AD-4112: without the list of its members, a restricted class can declare each name.
pub(super) const UNLISTED_CLASS: &str = "the classes of the value are not completely known, and \
     the type report does not list the members of each restricted class; write the type of the value";

/// AD-4112: the name of the member belongs to no restricted class, so the access is only counted.
pub(super) const UNRELATED_NAME: &str = "the classes of the value are not completely known; no \
     restricted class declares this member";

/// AD-4112: the grants do not cover the member of each class.
const SEVERAL_CLASSES: &str = "the value can have several classes, and the grant does not cover \
     this member of each class; grant it or write a narrower type";

fn unresolved_access(edge: &SymbolEdge) -> &'static str {
    match (edge.kind, edge.resolution) {
        (_, ResolutionKind::Partial) => "partial target evidence cannot verify grant.uses",
        (RelationshipKind::Calls, _) => "unresolved call target cannot verify grant.uses",
        _ => "unresolved member reference cannot verify grant.uses",
    }
}

/// Why an access of a restricted component has no decision.
pub(super) fn undecided_access(
    source: &Component,
    edge: &SymbolEdge,
    unrecorded: bool,
) -> &'static str {
    if unrecorded {
        UNRECORDED_MEMBER
    } else if edge.open_member.is_some() {
        OPEN_CLASSES
    } else if edge.exhaustive && edge.target.is_none() {
        SEVERAL_CLASSES
    } else if has_member_grants(source) {
        unresolved_access(edge)
    } else {
        unknown_receiver(edge)
    }
}

/// True when the member accesses of `source` need a decision.
pub(super) fn is_restricted(model: &Model, graph: &Graph, source: &Component) -> bool {
    has_member_grants(source) || can_reach_restriction(model, graph, source)
}

pub(super) fn has_member_grants(component: &Component) -> bool {
    component
        .requires()
        .iter()
        .flatten()
        .any(|grant| !grant.uses().is_empty())
}

/// True when a grant of `source` leads to a restricted member, so an access without a known target
/// can reach it.
fn can_reach_restriction(model: &Model, graph: &Graph, source: &Component) -> bool {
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

/// The other component that owns a named target without a declaration record.
pub(super) fn unrecorded_member<'m>(
    model: &'m Model,
    symbols: &Symbols,
    source: &Component,
    target_id: &str,
) -> Option<&'m Component> {
    let target = symbols.get(target_id)?;
    // The import rules check an item of a module. Only an item of a type is a member.
    let module_item = target
        .name
        .rsplit_once('.')
        .is_some_and(|(holder, _)| owner_of(model, holder).is_some());
    if target.defined || target.parent.is_some() || module_item {
        return None;
    }
    entity_owner(model, symbols, target_id).filter(|owner| owner.id() != source.id())
}

pub(super) fn resolve_member_target<'a, 'm>(
    model: &'m Model,
    symbols: &'a Symbols,
    target_id: &str,
) -> Option<(&'a SymbolEntity, &'a SymbolEntity, &'m Component)> {
    let member = symbols.get(target_id)?;
    if !matches!(
        member.kind,
        EntityKind::Attribute | EntityKind::EnumLiteral | EntityKind::Method
    ) {
        return None;
    }
    let owner_entity = symbols.get(member.parent.as_deref()?)?;
    let target_comp = entity_owner(model, symbols, target_id)?;
    Some((member, owner_entity, target_comp))
}
