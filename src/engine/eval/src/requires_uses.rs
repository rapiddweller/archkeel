// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Enforcement of explicit `Grant.uses` member permissions and `opaque` member-access boundaries.

use std::collections::{HashMap, HashSet};

use archkeel_contract::{
    Component, DeclaredTypeKind, EntityKind, MemberUse, RelationshipKind, Requirement,
    ResolutionKind, Selector,
};
use archkeel_facts::identity::{stable_id, Part};
use archkeel_model::{Cause, Model, Reason, SymbolEdge, SymbolEntity, Symbols};

#[path = "requires_uses_audit.rs"]
pub(super) mod audit;

use crate::cited::Cited;
use crate::requires::requires_aliases::ReexportAliases;
use crate::requires_cause::RequiresCause;
use crate::violation::Violation;
use audit::{entity_module_of, entity_owner, short_name_of, UsesAudit};

pub(super) fn check(
    rule_id: &str,
    model: &Model,
    violations: &mut Vec<Violation>,
    holds: &mut Vec<Reason>,
) -> UsesAudit {
    let mut audit = UsesAudit::default();
    let mut opaque_types: HashMap<&str, Vec<String>> = HashMap::new();
    for spec in model
        .declared_types()
        .iter()
        .filter(|t| t.lifecycle.is_none() && t.kind == DeclaredTypeKind::Opaque)
    {
        if let Some(binding) = &spec.binding {
            opaque_types
                .entry(&spec.component)
                .or_default()
                .push(binding.replacen(':', ".", 1));
        }
    }

    for graph in model.graph().evidence_all() {
        let symbols = model.profile_symbols(graph);
        let doors = graph.written_doors();
        // Scope grant.uses evidence checks to components belonging to this profile so a grant.uses
        // in one language profile does not hold an unrelated profile lacking symbol_sites.
        let profile_uses = model.component_rows().any(|c| {
            crate::profiles::component_in_evidence(model, c, graph) && has_member_grants(c)
        });
        if let Some(symbols) = symbols {
            check_symbol_edges(
                rule_id,
                model,
                symbols,
                &opaque_types,
                violations,
                holds,
                &mut audit,
            );
        }
        if !profile_uses {
            continue;
        }
        if doors.is_none() && (!graph.observed().analysis().symbol_sites || symbols.is_none()) {
            let reason = "collector states no member-access evidence for grant.uses";
            holds.push(Cause::Receipt(reason).into());
            audit.hold_profile(model, graph, reason);
        }
    }
    audit
}

fn has_member_grants(component: &Component) -> bool {
    component
        .requires()
        .iter()
        .flatten()
        .any(|grant| !grant.uses().is_empty())
}

// Only the call or reference can access a member. Its construction and result types
// are separate relationships. A decided local call has no target in this graph.
fn is_access(edge: &SymbolEdge) -> bool {
    matches!(
        edge.kind,
        RelationshipKind::Calls | RelationshipKind::References
    ) && edge.resolution != ResolutionKind::NotApplicable
}

fn unresolved_access(edge: &SymbolEdge) -> &'static str {
    match (edge.kind, edge.resolution) {
        (_, ResolutionKind::Partial) => "partial target evidence cannot verify grant.uses",
        (RelationshipKind::Calls, _) => "unresolved call target cannot verify grant.uses",
        _ => "unresolved member reference cannot verify grant.uses",
    }
}

// A static crossing requires an identified target. Partial resolution,
// or a target with uncertain status, still holds.
fn binding_access(model: &Model, edge: &SymbolEdge) -> bool {
    !crate::selection::static_structure(model.contract())
        || edge.target.is_some()
        || edge.resolution == ResolutionKind::Partial
}

fn check_symbol_edges(
    rule_id: &str,
    model: &Model,
    symbols: &Symbols,
    opaque_types: &HashMap<&str, Vec<String>>,
    violations: &mut Vec<Violation>,
    holds: &mut Vec<Reason>,
    audit: &mut UsesAudit,
) {
    let aliases = ReexportAliases::of(model);
    let mut emitted = HashSet::new();
    for edge in symbols.edges().iter().filter(|edge| is_access(edge)) {
        let Some(source_comp) = entity_owner(model, symbols, &edge.source) else {
            continue;
        };
        let Some(target_id) = edge
            .target
            .as_deref()
            .filter(|_| edge.resolution == ResolutionKind::Resolved)
        else {
            if !has_member_grants(source_comp) {
                continue;
            }
            let reason = unresolved_access(edge);
            if binding_access(model, edge) && emitted.insert((source_comp.id(), reason)) {
                holds.push(Cause::Receipt(reason).into());
            }
            audit.push_undecided(
                rule_id,
                source_comp,
                None,
                (&edge.evidence, edge.fact_id.as_deref()),
                reason,
                edge.reason.as_deref(),
            );
            continue;
        };
        let Some((member, owner_entity, target_comp)) =
            resolve_member_target(model, symbols, target_id)
        else {
            audit.record_nonmember(
                rule_id,
                model,
                symbols,
                &aliases,
                (source_comp, target_id, edge),
            );
            continue;
        };
        if source_comp.id() == target_comp.id() {
            continue;
        }
        let req = source_comp
            .requires()
            .iter()
            .flatten()
            .find(|r| r.component() == target_comp.label());
        match check_member_permission(
            req,
            member,
            owner_entity,
            target_comp,
            opaque_types,
            &aliases,
        ) {
            Permission::Allowed => audit.record_member(
                rule_id,
                model,
                symbols,
                &aliases,
                (source_comp, target_comp),
                (
                    member,
                    owner_entity,
                    &edge.evidence,
                    edge.fact_id.as_deref(),
                ),
            ),
            Permission::Ambiguous => {
                let reason = "ambiguous re-export alias cannot verify grant.uses";
                if emitted.insert((source_comp.id(), reason)) {
                    holds.push(Cause::Receipt(reason).into());
                }
                audit.push_undecided(
                    rule_id,
                    source_comp,
                    Some(target_comp),
                    (&edge.evidence, edge.fact_id.as_deref()),
                    reason,
                    None,
                );
            }
            Permission::Denied(reason_sym, cause) => {
                violations.push(symbol_edge_violation(
                    rule_id,
                    symbols,
                    (
                        &edge.source,
                        target_id,
                        &edge.evidence,
                        edge.fact_id.as_deref(),
                    ),
                    (source_comp, target_comp),
                    (member, reason_sym, cause),
                ));
            }
        }
    }
}

fn resolve_member_target<'a, 'm>(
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

enum Permission {
    Allowed,
    Ambiguous,
    Denied(String, RequiresCause),
}

enum UseMatch {
    Matched,
    Ambiguous,
    Mismatch,
}

fn check_member_permission(
    requirement: Option<&Requirement>,
    member: &SymbolEntity,
    owner_entity: &SymbolEntity,
    target: &Component,
    opaque_types: &HashMap<&str, Vec<String>>,
    aliases: &ReexportAliases,
) -> Permission {
    // Without a `requires` entry the whole dependency is undeclared, not one port.
    let unlisted = if requirement.is_some() {
        RequiresCause::MissingPort
    } else {
        RequiresCause::Undeclared
    };
    let member_short = short_name_of(&member.name);
    let owner_short = short_name_of(&owner_entity.name);
    if member.kind == EntityKind::Method {
        match method_matches(
            target.planned().iter().flatten(),
            member,
            member_short,
            owner_entity,
            aliases,
        ) {
            Some(true) => {
                return Permission::Denied(
                    format!("planned:{owner_short}.{member_short}"),
                    unlisted,
                )
            }
            None => return Permission::Ambiguous,
            Some(false) => {}
        }
    }
    if let Some(permission) = requirement
        .and_then(|grant| declared_member_permission(grant, member, owner_entity, aliases))
    {
        return permission;
    }
    if member.kind == EntityKind::Attribute {
        let opaque_bindings = opaque_types
            .get(target.label().as_text())
            .into_iter()
            .flatten();
        return match any_equivalent(aliases, opaque_bindings, &owner_entity.name) {
            Some(true) => {
                Permission::Denied(format!("opaque:{owner_short}.{member_short}"), unlisted)
            }
            None => Permission::Ambiguous,
            Some(false) => Permission::Allowed,
        };
    }
    Permission::Allowed
}

fn declared_member_permission(
    grant: &Requirement,
    member: &SymbolEntity,
    owner: &SymbolEntity,
    aliases: &ReexportAliases,
) -> Option<Permission> {
    let restricted = if grant.uses().is_empty() {
        any_equivalent(
            aliases,
            grant
                .type_bindings()
                .iter()
                .map(|binding| binding.replacen(':', ".", 1)),
            &owner.name,
        )
    } else {
        Some(true)
    };
    if restricted == Some(false) {
        return None;
    }

    let member_name = short_name_of(&member.name);
    let mut ambiguous = restricted.is_none();
    for used in grant
        .uses()
        .iter()
        .filter(|used| used.members.iter().any(|m| m == member_name))
    {
        match member_use_matches(used, owner, aliases) {
            UseMatch::Matched => return Some(Permission::Allowed),
            UseMatch::Ambiguous => ambiguous = true,
            UseMatch::Mismatch => {}
        }
    }
    if member.kind == EntityKind::Method {
        match method_matches(
            grant.operation_and_module_ports(),
            member,
            member_name,
            owner,
            aliases,
        ) {
            Some(true) => return Some(Permission::Allowed),
            None => ambiguous = true,
            Some(false) => {}
        }
    }
    if ambiguous {
        return Some(Permission::Ambiguous);
    }
    let type_name = short_name_of(&owner.name);
    Some(Permission::Denied(
        format!("uses:{type_name}.{member_name}"),
        RequiresCause::DeniedMember {
            type_name: type_name.to_owned(),
            member: member_name.to_owned(),
        },
    ))
}

fn symbol_edge_violation(
    rule_id: &str,
    symbols: &Symbols,
    (src_id, dst_id, ev, fact_id): (&str, &str, &[String], Option<&str>),
    (source_comp, target_comp): (&Component, &Component),
    (member, symbol, cause): (&SymbolEntity, String, RequiresCause),
) -> Violation {
    let src_mod =
        entity_module_of(symbols, src_id).unwrap_or_else(|| source_comp.label().as_text());
    let dst_mod =
        entity_module_of(symbols, dst_id).unwrap_or_else(|| target_comp.label().as_text());
    Violation::Unrequired {
        id: stable_id(
            "VIO",
            &[
                Part::Text(rule_id),
                Part::Text(source_comp.label().as_text()),
                Part::Text(target_comp.label().as_text()),
                Part::Text(&member.name),
                Part::Text(fact_id.unwrap_or_default()),
            ],
        ),
        rule: rule_id.to_owned(),
        cited: Cited {
            possible: false,
            import: fact_id.map(str::to_owned),
            source_module: src_mod.to_owned(),
            target_module: dst_mod.to_owned(),
            source_component: Some(source_comp.label().as_text().to_owned()),
            target_component: Some(target_comp.label().as_text().to_owned()),
            evidence: ev.to_vec(),
        },
        source_component: source_comp.label().as_text().to_owned(),
        target_component: target_comp.label().as_text().to_owned(),
        cause,
        symbol: Some(symbol),
    }
}

fn member_use_matches(
    used: &MemberUse,
    owner_entity: &SymbolEntity,
    aliases: &ReexportAliases,
) -> UseMatch {
    if let Some(binding) = used.type_binding.as_deref() {
        let bound = binding.replacen(':', ".", 1);
        return match aliases.equivalent(&bound, &owner_entity.name) {
            Some(true) => UseMatch::Matched,
            None => UseMatch::Ambiguous,
            Some(false) => UseMatch::Mismatch,
        };
    }
    if aliases.is_ambiguous(&owner_entity.name) {
        return UseMatch::Ambiguous;
    }
    if short_name_of(&owner_entity.name) == used.type_name {
        UseMatch::Matched
    } else {
        UseMatch::Mismatch
    }
}

fn any_equivalent(
    aliases: &ReexportAliases,
    candidates: impl IntoIterator<Item = impl AsRef<str>>,
    target: &str,
) -> Option<bool> {
    let mut ambiguous = false;
    for candidate in candidates {
        match aliases.equivalent(candidate.as_ref(), target) {
            Some(true) => return Some(true),
            None => ambiguous = true,
            Some(false) => {}
        }
    }
    (!ambiguous).then_some(false)
}

fn method_matches<'a>(
    through: impl Iterator<Item = &'a Selector>,
    member: &SymbolEntity,
    member_short: &str,
    owner_entity: &SymbolEntity,
    aliases: &ReexportAliases,
) -> Option<bool> {
    let mut owners = Vec::new();
    for p in through {
        let port = p.as_text().replacen(':', ".", 1);
        if port == member.name {
            return Some(true);
        }
        if let Some((owner, _)) = port.rsplit_once('.').filter(|(_, m)| *m == member_short) {
            owners.push(owner.to_owned());
        }
    }
    any_equivalent(aliases, owners, &owner_entity.name)
}
