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
use archkeel_facts::reason::GapKind;
use archkeel_model::{
    Cause, Graph, MissingSymbols, Model, Reason, SymbolEdge, SymbolEntity, Symbols,
};

#[path = "requires_uses_audit.rs"]
pub(super) mod audit;
#[path = "requires_member_evidence.rs"]
pub(super) mod evidence;
#[path = "requires_projection.rs"]
mod projection;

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
        // Scope grant.uses evidence checks to components belonging to this profile so a grant.uses
        // in one language profile does not hold an unrelated profile lacking symbol_sites.
        let profile_uses = model.component_rows().any(|c| {
            crate::profiles::component_in_evidence(model, c, graph) && has_member_grants(c)
        });
        let unread = match model.profile_symbols(graph) {
            Ok(symbols) => {
                check_symbol_edges(
                    rule_id,
                    (model, graph),
                    symbols,
                    &opaque_types,
                    violations,
                    holds,
                    &mut audit,
                );
                None
            }
            Err(missing) if profile_uses => evidence::unread(graph, missing),
            Err(missing) if evidence::restricts_members(model, graph) => {
                evidence::unread_restriction(graph, missing)
            }
            // The contract restricts no member here, so no verdict needs the reads.
            Err(
                MissingSymbols::NotCollected(_)
                | MissingSymbols::NoMemberReads(_)
                | MissingSymbols::NotRequested
                | MissingSymbols::Refused(_),
            ) => None,
        };
        if let Some(why) = unread {
            holds.push(Cause::InputHold(GapKind::Other, why).into());
            audit.hold_profile(model, graph, "the member reads were not checked");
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

/// AD-4555: the consumer has no grant with `uses`, but its grants lead to a restricted member.
const UNKNOWN_RECEIVER: &str = "an access without a known target can reach a restricted member; \
     write the type of the value that the code reads from";

/// AD-4522: the analyzer names the member, but the scan has no declaration of it.
const UNRECORDED_MEMBER: &str = "the scan has no record of the member that the code reads; \
     review this read by hand";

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
    (model, graph): (&Model, &Graph),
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
        let target = edge
            .target
            .as_deref()
            .filter(|_| edge.resolution == ResolutionKind::Resolved);
        let limited = || {
            has_member_grants(source_comp)
                || evidence::can_reach_restriction(model, graph, source_comp)
        };
        let unrecorded = target
            .and_then(|id| unrecorded_member(model, symbols, source_comp, id))
            .filter(|_| limited());
        let Some(target_id) = target.filter(|_| unrecorded.is_none()) else {
            let reason = if unrecorded.is_some() {
                UNRECORDED_MEMBER
            } else if has_member_grants(source_comp) {
                unresolved_access(edge)
            } else if limited() {
                UNKNOWN_RECEIVER
            } else {
                continue;
            };
            if binding_access(model, edge) && emitted.insert((source_comp.id(), reason)) {
                holds.push(Cause::Receipt(reason).into());
            }
            audit.push_undecided(
                rule_id,
                source_comp,
                unrecorded,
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
            (model, symbols),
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
                let reason =
                    "member owner, publication route or visibility cannot verify grant.uses";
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
                    edge,
                    (source_comp, target_comp),
                    (member, reason_sym, cause),
                ));
            }
        }
    }
}

/// The other component that owns a named target without a declaration record.
fn unrecorded_member<'m>(
    model: &'m Model,
    symbols: &Symbols,
    source: &Component,
    target_id: &str,
) -> Option<&'m Component> {
    if symbols.get(target_id)?.defined {
        return None;
    }
    entity_owner(model, symbols, target_id).filter(|owner| owner.id() != source.id())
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

fn check_member_permission(
    requirement: Option<&Requirement>,
    member: &SymbolEntity,
    owner_entity: &SymbolEntity,
    target: &Component,
    opaque_types: &HashMap<&str, Vec<String>>,
    aliases: &ReexportAliases,
    evidence: (&Model, &Symbols),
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
    if let Some(permission) = requirement.and_then(|grant| {
        declared_member_permission(grant, member, owner_entity, aliases, target, evidence)
    }) {
        return permission;
    }
    // An unrelated operation or module grant does not select a record projection.
    match projection::owner(evidence.0, target, owner_entity, aliases) {
        Some(true) => {
            return Permission::Denied(format!("uses:{owner_short}.{member_short}"), unlisted)
        }
        None => return Permission::Ambiguous,
        Some(false) => {}
    }
    if member.kind == EntityKind::Attribute {
        let opaque_bindings = opaque_types
            .get(target.label().as_text())
            .into_iter()
            .flatten();
        return match aliases.any_equivalent(opaque_bindings, &owner_entity.name) {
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
    target: &Component,
    (model, symbols): (&Model, &Symbols),
) -> Option<Permission> {
    let restricted = if grant.uses().is_empty() {
        aliases.any_equivalent(
            grant
                .type_bindings()
                .iter()
                .map(|binding| binding.replacen(':', ".", 1)),
            &owner.name,
        )
    } else {
        Some(true)
    };
    let member_name = short_name_of(&member.name);
    let mut ambiguous = restricted.is_none();
    for used in grant.uses() {
        let projected = member.kind == EntityKind::Attribute && used.projection;
        if !projected && !used.members.iter().any(|m| m == member_name) {
            continue;
        }
        let permitted = match member_use_matches(used, owner, aliases) {
            Some(true) if projected => {
                projection::public_field(model, symbols, aliases, target, used, owner, member)
            }
            // A named grant on a projected record can only be a method.
            Some(true) if member.kind != EntityKind::Method => {
                Some(!model.declared_types().iter().any(|ty| {
                    ty.component == target.label().as_text()
                        && ty.name == used.type_name
                        && ty.kind == DeclaredTypeKind::Projection
                }))
            }
            other => other,
        };
        match permitted {
            Some(true) => return Some(Permission::Allowed),
            None => ambiguous = true,
            Some(false) => {}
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
    if restricted == Some(false) {
        return None;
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
    edge: &SymbolEdge,
    (source_comp, target_comp): (&Component, &Component),
    (member, symbol, cause): (&SymbolEntity, String, RequiresCause),
) -> Violation {
    let src_mod =
        entity_module_of(symbols, &edge.source).unwrap_or_else(|| source_comp.label().as_text());
    let dst_mod =
        entity_module_of(symbols, &member.id).unwrap_or_else(|| target_comp.label().as_text());
    Violation::Unrequired {
        id: stable_id(
            "VIO",
            &[
                Part::Text(rule_id),
                Part::Text(source_comp.label().as_text()),
                Part::Text(target_comp.label().as_text()),
                Part::Text(&member.name),
                Part::Text(edge.fact_id.as_deref().unwrap_or_default()),
            ],
        ),
        rule: rule_id.to_owned(),
        cited: Cited {
            possible: false,
            import: edge.fact_id.clone(),
            source_module: src_mod.to_owned(),
            target_module: dst_mod.to_owned(),
            source_component: Some(source_comp.label().as_text().to_owned()),
            target_component: Some(target_comp.label().as_text().to_owned()),
            evidence: edge.evidence.clone(),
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
) -> Option<bool> {
    if let Some(binding) = used.type_binding.as_deref() {
        let bound = binding.replacen(':', ".", 1);
        return aliases.equivalent(&bound, &owner_entity.name);
    }
    (!aliases.is_ambiguous(&owner_entity.name))
        .then(|| short_name_of(&owner_entity.name) == used.type_name)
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
    aliases.any_equivalent(owners, &owner_entity.name)
}
