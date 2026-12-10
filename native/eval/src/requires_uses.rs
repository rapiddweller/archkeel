// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Enforcement of explicit `Grant.uses` member permissions and `opaque` member-access boundaries.

use std::collections::{HashMap, HashSet};

use archkeel_contract::{
    Component, DeclaredTypeKind, EntityKind, MemberUse, ResolutionKind, Selector,
};
use archkeel_facts::identity::{stable_id, Part};
use archkeel_model::{owner_of, Cause, Model, Reason, SymbolEntity, Symbols};

use crate::requires::requires_aliases::ReexportAliases;
use crate::violation::{Cited, Violation};

pub(super) fn check(
    rule_id: &str,
    model: &Model,
    violations: &mut Vec<Violation>,
    holds: &mut Vec<Reason>,
) -> super::UsesAudit {
    let mut audit = super::UsesAudit::default();
    let opaque_types: HashMap<(&str, &str), ()> = model
        .declared_types()
        .iter()
        .filter(|t| t.lifecycle.is_none() && t.kind == DeclaredTypeKind::Opaque)
        .filter_map(|t| {
            t.binding
                .as_deref()
                .map(|b| ((t.component.as_str(), b), ()))
        })
        .collect();

    for graph in model.graph().evidence_all() {
        let symbols = model.profile_symbols(graph);
        let doors = graph.written_doors();
        // Scope grant.uses evidence checks to components belonging to this profile so a grant.uses
        // in one language profile does not hold an unrelated profile lacking symbol_sites.
        let profile_uses = model.component_rows().any(|c| {
            crate::profiles::component_in_evidence(model, c, graph)
                && c.requires()
                    .iter()
                    .flat_map(|list| list.iter())
                    .any(|r| !r.uses().is_empty())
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
        if let Some(doors) = doors {
            crate::requires_written::check_uses(
                rule_id,
                model,
                doors,
                violations,
                holds,
                &mut audit.held_uses,
            );
        } else if !graph.observed().analysis().symbol_sites || symbols.is_none() {
            let reason = "collector states no member-access evidence for grant.uses";
            holds.push(Cause::Receipt(reason).into());
            audit.hold_profile(model, graph, reason);
        }
    }
    audit
}

fn check_symbol_edges(
    rule_id: &str,
    model: &Model,
    symbols: &Symbols,
    opaque_types: &HashMap<(&str, &str), ()>,
    violations: &mut Vec<Violation>,
    holds: &mut Vec<Reason>,
    audit: &mut super::UsesAudit,
) {
    let aliases = ReexportAliases::of(model);
    let mut emitted_unresolved = HashSet::new();
    let mut emitted_ambiguous = HashSet::new();
    for edge in symbols.edges() {
        let Some(source_comp) = entity_owner(model, symbols, &edge.source) else {
            continue;
        };
        let has_uses = source_comp
            .requires()
            .iter()
            .flat_map(|list| list.iter())
            .any(|r| !r.uses().is_empty());
        if edge.resolution != ResolutionKind::Resolved || edge.target.is_none() {
            if has_uses {
                let reason = "unresolved member reference cannot verify grant.uses";
                let first = emitted_unresolved.insert(source_comp.id());
                holds.extend(first.then(|| Cause::Receipt(reason).into()));
                audit.push_undecided(rule_id, source_comp, None, &edge.evidence, reason);
            }
            continue;
        }
        let Some(target_id) = edge.target.as_deref() else {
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
                (source_comp, target_id, &edge.evidence),
            );
            continue;
        };
        if source_comp.id() == target_comp.id() {
            continue;
        }
        let req = source_comp
            .requires()
            .iter()
            .flat_map(|list| list.iter())
            .find(|r| r.component() == target_comp.label());
        match check_member_permission(
            req.map(|r| (r.uses().as_slice(), r.through().as_slice())),
            member,
            owner_entity,
            target_comp.label().as_text(),
            opaque_types,
            &aliases,
        ) {
            Permission::Allowed => audit.record_member(
                rule_id,
                model,
                symbols,
                &aliases,
                (source_comp, target_comp),
                (member, owner_entity, &edge.evidence),
            ),
            Permission::Ambiguous => {
                let reason = "ambiguous re-export alias cannot verify grant.uses";
                if emitted_ambiguous.insert(source_comp.id()) {
                    holds.push(Cause::Receipt(reason).into());
                }
                audit.push_undecided(
                    rule_id,
                    source_comp,
                    Some(target_comp),
                    &edge.evidence,
                    reason,
                );
            }
            Permission::Denied(reason_sym) => {
                violations.push(symbol_edge_violation(
                    rule_id,
                    symbols,
                    (&edge.source, target_id, &edge.evidence),
                    (source_comp, target_comp, req.is_some()),
                    (member, reason_sym),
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
    Denied(String),
}

enum UseMatch {
    Matched,
    Ambiguous,
    Mismatch,
}

fn check_member_permission(
    uses_through: Option<(&[MemberUse], &[Selector])>,
    member: &SymbolEntity,
    owner_entity: &SymbolEntity,
    target_label: &str,
    opaque_types: &HashMap<(&str, &str), ()>,
    aliases: &ReexportAliases,
) -> Permission {
    let member_short = super::short_name_of(&member.name);
    let owner_short = super::short_name_of(&owner_entity.name);
    if let Some((uses, through)) = uses_through.filter(|(u, _)| !u.is_empty()) {
        let mut ambiguous = false;
        let mut matched: Option<&MemberUse> = None;
        for u in uses {
            match member_use_matches(u, owner_entity, aliases) {
                UseMatch::Matched => {
                    matched = Some(u);
                    break;
                }
                UseMatch::Ambiguous => ambiguous = true,
                UseMatch::Mismatch => {}
            }
        }
        let through_match = if member.kind == EntityKind::Method {
            method_in_through(through, member, member_short, owner_entity, aliases)
        } else {
            Some(false)
        };
        if through_match == Some(true)
            || matched.is_some_and(|u| u.members.iter().any(|m| m == member_short))
        {
            return Permission::Allowed;
        }
        if ambiguous || through_match.is_none() {
            return Permission::Ambiguous;
        }
        return Permission::Denied(format!("uses:{owner_short}.{member_short}"));
    }
    if member.kind == EntityKind::Attribute {
        let opaque_bindings = opaque_types
            .keys()
            .filter(|&&(comp, _)| comp == target_label)
            .map(|&(_, binding)| binding.replacen(':', ".", 1));
        return match any_equivalent(aliases, opaque_bindings, &owner_entity.name) {
            Some(true) => Permission::Denied(format!("opaque:{owner_short}.{member_short}")),
            None => Permission::Ambiguous,
            Some(false) => Permission::Allowed,
        };
    }
    Permission::Allowed
}

fn symbol_edge_violation(
    rule_id: &str,
    symbols: &Symbols,
    (src_id, dst_id, ev): (&str, &str, &[String]),
    (source_comp, target_comp, has_grant): (&Component, &Component, bool),
    (member, symbol): (&SymbolEntity, String),
) -> Violation {
    let src_mod =
        super::entity_module_of(symbols, src_id).unwrap_or_else(|| source_comp.label().as_text());
    let dst_mod =
        super::entity_module_of(symbols, dst_id).unwrap_or_else(|| target_comp.label().as_text());
    Violation::Unrequired {
        id: stable_id(
            "VIO",
            &[
                Part::Text(rule_id),
                Part::Text(source_comp.label().as_text()),
                Part::Text(target_comp.label().as_text()),
                Part::Text(&member.name),
            ],
        ),
        rule: rule_id.to_owned(),
        cited: Cited {
            possible: false,
            import: member.id.clone(),
            source_module: src_mod.to_owned(),
            target_module: dst_mod.to_owned(),
            source_component: Some(source_comp.label().as_text().to_owned()),
            target_component: Some(target_comp.label().as_text().to_owned()),
            evidence: ev.to_vec(),
        },
        source_component: source_comp.label().as_text().to_owned(),
        target_component: target_comp.label().as_text().to_owned(),
        has_grant,
        symbol: Some(symbol),
    }
}

pub(super) fn entity_owner<'m>(
    model: &'m Model,
    symbols: &Symbols,
    entity_id: &str,
) -> Option<&'m Component> {
    for anc in symbols.ancestors(entity_id) {
        if let Some(mod_name) = anc.strip_prefix("module:") {
            if let Some(cid) = owner_of(model, mod_name) {
                return model.component_by_id(cid);
            }
        }
    }
    let qualified = symbols.get(entity_id)?.name.as_str();
    let best = model
        .graph()
        .module_rows()
        .map(|(_, m)| m.name())
        .filter(|m| {
            qualified == *m
                || qualified
                    .strip_prefix(m)
                    .is_some_and(|r| r.starts_with('.'))
        })
        .max_by_key(|m| m.len())?;
    let cid = owner_of(model, best)?;
    model.component_by_id(cid)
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
    if super::short_name_of(&owner_entity.name) == used.type_name {
        UseMatch::Matched
    } else {
        UseMatch::Mismatch
    }
}

fn any_equivalent(
    aliases: &ReexportAliases,
    candidates: impl IntoIterator<Item = String>,
    target: &str,
) -> Option<bool> {
    let mut ambiguous = false;
    for candidate in candidates {
        match aliases.equivalent(&candidate, target) {
            Some(true) => return Some(true),
            None => ambiguous = true,
            Some(false) => {}
        }
    }
    (!ambiguous).then_some(false)
}

fn method_in_through(
    through: &[Selector],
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
