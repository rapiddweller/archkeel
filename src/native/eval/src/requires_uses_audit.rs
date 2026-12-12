// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Record decisions for member-use evidence and resolve their owners.

use std::collections::HashMap;

use archkeel_contract::{Component, RelationshipKind};
use archkeel_model::{owner_of, Graph, Model, SymbolEntity, Symbols};

use crate::crossing::port_matches;
use crate::decide::{AccessDecision, AccessVerdict};
use crate::provider_door::covers_port;
use crate::requires::requires_aliases::ReexportAliases;

#[derive(Default)]
pub(crate) struct UsesAudit {
    pub(crate) held_uses: HashMap<String, &'static str>,
    held_sites: HashMap<String, &'static str>,
    pub(crate) decisions: Vec<AccessDecision>,
}

impl UsesAudit {
    pub(crate) fn hold_comp(&mut self, comp: &Component, reason: &'static str) {
        self.held_uses
            .entry(comp.label().as_text().to_owned())
            .or_insert(reason);
    }

    pub(crate) fn hold_for(&self, decision: &AccessDecision) -> Option<&'static str> {
        self.held_uses
            .get(&decision.source_component)
            .or_else(|| {
                decision
                    .evidence
                    .iter()
                    .find_map(|id| self.held_sites.get(id))
            })
            .copied()
    }

    pub(crate) fn hold_profile(&mut self, model: &Model, graph: &Graph, reason: &'static str) {
        for c in model.component_rows() {
            if crate::profiles::component_in_evidence(model, c, graph)
                && c.requires()
                    .iter()
                    .flat_map(|list| list.iter())
                    .any(|r| !r.uses().is_empty())
            {
                self.hold_comp(c, reason);
            }
        }
    }

    pub(crate) fn push_undecided(
        &mut self,
        rule_id: &str,
        source: &Component,
        target: Option<&Component>,
        (ev, fact_id): (&[String], Option<&str>),
        reason: &'static str,
    ) {
        if ev.is_empty() {
            self.hold_comp(source, reason);
        }
        for id in ev {
            self.held_sites.entry(id.clone()).or_insert(reason);
        }
        self.decisions.push(AccessDecision {
            rule: rule_id.to_owned(),
            verdict: AccessVerdict::Undecided,
            fact_id: fact_id.map(str::to_owned),
            evidence: ev.to_vec(),
            source_component: source.label().as_text().to_owned(),
            target_component: target.map_or_else(String::new, |t| t.label().as_text().to_owned()),
            observed_binding: None,
            contract_declaration: None,
            granted_operation: None,
            reason: Some(reason.to_owned()),
            uses_constrained: false,
        });
    }

    fn push_covered(&mut self, decision: AccessDecision) {
        if decision.fact_id.is_some() {
            self.decisions.push(decision);
        }
    }

    pub(crate) fn record_member(
        &mut self,
        rule_id: &str,
        model: &Model,
        symbols: &Symbols,
        aliases: &ReexportAliases,
        (source, target): (&Component, &Component),
        (member, owner_entity, ev, fact_id): (
            &SymbolEntity,
            &SymbolEntity,
            &[String],
            Option<&str>,
        ),
    ) {
        let member_short = short_name_of(&member.name);
        let owner_short = short_name_of(&owner_entity.name);
        let owner_mod = entity_module_of(symbols, &owner_entity.id);
        let Some((granted_op, uses_constrained, published_ok)) = match_member_grant(
            source,
            target,
            model,
            aliases,
            member,
            owner_entity,
            owner_mod,
        ) else {
            return;
        };
        if !uses_constrained && !published_ok {
            return;
        }
        let binding = owner_mod.map_or_else(
            || member.name.clone(),
            |m| format!("{m}:{owner_short}.{member_short}"),
        );
        self.push_covered(AccessDecision {
            rule: rule_id.to_owned(),
            verdict: AccessVerdict::Covered,
            fact_id: fact_id.map(str::to_owned),
            evidence: ev.to_vec(),
            source_component: source.label().as_text().to_owned(),
            target_component: target.label().as_text().to_owned(),
            observed_binding: Some(binding),
            contract_declaration: Some(crate::crossing::grant_declaration(source, target)),
            granted_operation: granted_op,
            reason: None,
            uses_constrained,
        });
    }

    pub(crate) fn record_nonmember(
        &mut self,
        rule_id: &str,
        model: &Model,
        symbols: &Symbols,
        aliases: &ReexportAliases,
        (source, target_id, edge): (&Component, &str, &archkeel_model::SymbolEdge),
    ) {
        let Some(target) = entity_owner(model, symbols, target_id) else {
            return;
        };
        if source.id() == target.id() {
            return;
        }
        let Some(target_entity) = symbols.get(target_id) else {
            return;
        };
        let Some(target_mod) = entity_module_of(symbols, target_id) else {
            return;
        };
        let sym = short_name_of(&target_entity.name);
        let binding_operation = match edge.kind {
            RelationshipKind::References => Some(false),
            RelationshipKind::Calls | RelationshipKind::Creates => Some(true),
            _ => None,
        };
        let direct = covers_port(model, target, target_mod, sym) == Ok(true);
        let matched = if direct {
            crate::crossing::find_req_match(model, source, target, binding_operation, |port| {
                port_matches(port, target_mod, Some(sym), true)
            })
        } else {
            None
        }
        .or_else(|| {
            find_alias_req_match(
                source,
                target,
                model,
                aliases,
                &target_entity.name,
                binding_operation,
            )
        });
        let Some((granted_op, uses_constrained)) = matched else {
            return;
        };
        self.push_covered(AccessDecision {
            rule: rule_id.to_owned(),
            verdict: AccessVerdict::Covered,
            fact_id: edge.fact_id.clone(),
            evidence: edge.evidence.clone(),
            source_component: source.label().as_text().to_owned(),
            target_component: target.label().as_text().to_owned(),
            observed_binding: Some(format!("{target_mod}:{sym}")),
            contract_declaration: Some(crate::crossing::grant_declaration(source, target)),
            granted_operation: granted_op,
            reason: None,
            uses_constrained,
        });
    }
}

pub(crate) fn short_name_of(qualified: &str) -> &str {
    qualified.rsplit('.').next().unwrap_or(qualified)
}

pub(crate) fn entity_module_of<'a>(symbols: &'a Symbols, entity_id: &str) -> Option<&'a str> {
    symbols
        .ancestors(entity_id)
        .into_iter()
        .find(|id| id.starts_with("module:"))
        .and_then(|id| symbols.get(&id).map(|e| e.name.as_str()))
        .or_else(|| symbols.get(entity_id)?.name.split('.').next())
}

fn find_alias_req_match(
    source: &Component,
    target: &Component,
    model: &Model,
    aliases: &ReexportAliases,
    target_qualified: &str,
    binding_operation: Option<bool>,
) -> Option<(Option<String>, bool)> {
    crate::crossing::find_req_match(model, source, target, binding_operation, |port| {
        let (p_mod, p_sym) = port.split_once(':')?;
        if owner_of(model, p_mod).and_then(|c| model.component_by_id(c)) != Some(target)
            || covers_port(model, target, p_mod, p_sym) != Ok(true)
        {
            return Some(false);
        }
        aliases.equivalent(&port.replacen(':', ".", 1), target_qualified)
    })
}

fn match_member_grant(
    source: &Component,
    target: &Component,
    model: &Model,
    aliases: &ReexportAliases,
    member: &SymbolEntity,
    owner_entity: &SymbolEntity,
    owner_mod: Option<&str>,
) -> Option<(Option<String>, bool, bool)> {
    let owner_short = short_name_of(&owner_entity.name);
    for req in source
        .requires()
        .iter()
        .flatten()
        .filter(|entry| entry.component() == target.label())
    {
        let Some(op) = crate::crossing::selector_match(
            req.operation_and_module_ports(),
            req.granted_operations(),
            req.type_bindings(),
            |port| {
                let qual = port.replacen(':', ".", 1);
                if qual == member.name || qual == owner_entity.name {
                    return Some(true);
                }
                if aliases.equivalent(&qual, &owner_entity.name) == Some(true) {
                    return Some(true);
                }
                if !port.contains(':') {
                    return owner_mod.map(|m| archkeel_model::in_scope(m, port));
                }
                Some(false)
            },
        ) else {
            continue;
        };
        let alias_pub = req
            .operation_and_module_ports()
            .map(|port| port.as_text())
            .chain(req.type_bindings().iter().map(String::as_str))
            .any(|port| {
                let Some((p_mod, p_sym)) = port.split_once(':') else {
                    return false;
                };
                owner_of(model, p_mod).and_then(|c| model.component_by_id(c)) == Some(target)
                    && covers_port(model, target, p_mod, p_sym) == Ok(true)
                    && aliases.equivalent(&port.replacen(':', ".", 1), &owner_entity.name)
                        == Some(true)
            });
        let published_ok = owner_mod
            .is_some_and(|m| covers_port(model, target, m, owner_short) == Ok(true))
            || alias_pub;
        return Some((op, !req.uses().is_empty(), published_ok));
    }
    None
}

pub(crate) fn entity_owner<'m>(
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

#[cfg(test)]
mod site_identity_tests {
    use super::{AccessDecision, AccessVerdict, UsesAudit};

    #[test]
    fn synthetic_covered_decision_has_no_site_and_is_not_published() {
        let mut audit = UsesAudit::default();
        let decision = AccessDecision {
            rule: "REQ".to_owned(),
            verdict: AccessVerdict::Covered,
            fact_id: None,
            evidence: vec!["EVD-1".to_owned()],
            source_component: "consumer".to_owned(),
            target_component: "provider".to_owned(),
            observed_binding: Some("pkg:Item".to_owned()),
            contract_declaration: None,
            granted_operation: None,
            reason: None,
            uses_constrained: false,
        };
        audit.push_covered(decision);
        assert!(audit.decisions.is_empty());
    }
}
