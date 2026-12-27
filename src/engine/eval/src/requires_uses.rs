// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Enforcement of explicit `Grant.uses` member permissions and `opaque` member-access boundaries.

use std::collections::HashMap;

use archkeel_contract::{Component, DeclaredTypeKind, RelationshipKind, ResolutionKind};
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::reason::GapKind;
use archkeel_model::{
    Cause, Graph, MissingSymbols, Model, Reason, SymbolEdge, SymbolEntity, Symbols,
};

#[path = "requires_uses_audit.rs"]
pub(super) mod audit;
#[path = "requires_member_evidence.rs"]
pub(super) mod evidence;
#[path = "requires_permission.rs"]
mod permission;
#[path = "requires_restrictions.rs"]
mod restrictions;

use crate::cited::Cited;
use crate::requires_cause::RequiresCause;
use crate::violation::Violation;
use audit::{entity_module_of, entity_owner, UsesAudit};
use permission::Permission;
use restrictions::Restrictions;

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
            crate::profiles::component_in_evidence(model, c, graph)
                && evidence::has_member_grants(c)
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

// Only the call or reference can access a member. Its construction and result types
// are separate relationships. A decided local call has no target in this graph.
fn is_access(edge: &SymbolEdge) -> bool {
    matches!(
        edge.kind,
        RelationshipKind::Calls | RelationshipKind::References
    ) && edge.resolution != ResolutionKind::NotApplicable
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
    let mut restrictions = Restrictions::of(model, symbols, opaque_types);
    for edge in symbols.edges().iter().filter(|edge| is_access(edge)) {
        let Some(source_comp) = entity_owner(model, symbols, &edge.source) else {
            continue;
        };
        let target = edge
            .target
            .as_deref()
            .filter(|_| edge.resolution == ResolutionKind::Resolved);
        let unrecorded = target
            .and_then(|id| evidence::unrecorded_member(model, symbols, source_comp, id))
            .filter(|_| evidence::is_restricted(model, graph, source_comp));
        let Some(target_id) = target.filter(|_| unrecorded.is_none()) else {
            // A denied class of a complete list decides, also for a reader without a restricted grant.
            if !evidence::is_restricted(model, graph, source_comp)
                && (!edge.exhaustive || restrictions.grants_each(source_comp, edge, false))
            {
                continue;
            }
            restrictions.undecided(rule_id, (source_comp, edge), unrecorded, holds, audit);
            continue;
        };
        let Some((member, owner_entity, target_comp)) =
            evidence::resolve_member_target(model, symbols, target_id)
        else {
            audit.record_nonmember(
                rule_id,
                model,
                symbols,
                &restrictions.aliases,
                (source_comp, target_id, edge),
            );
            continue;
        };
        if source_comp.id() == target_comp.id() {
            continue;
        }
        let (target_comp, permission) =
            restrictions.routed_permission(source_comp, edge, (member, owner_entity, target_comp));
        match permission {
            Permission::Allowed => audit.record_member(
                rule_id,
                model,
                symbols,
                &restrictions.aliases,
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
                restrictions.hold(source_comp, reason, holds);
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
