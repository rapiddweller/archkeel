// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Consumer-side enforcement of `Grant.obligation` (`required`) under `complete_requires`.

use std::collections::{HashMap, HashSet};

use archkeel_contract::Component;
use archkeel_facts::identity::{stable_id, Part};
use archkeel_model::{owner_of, Cause, ComponentId, Graph, Model, Reason, SymbolEntity, Symbols};

#[path = "requires_uses.rs"]
mod requires_uses;

use crate::crossing::{port_matches, Crossing};
use crate::decide::{AccessDecision, AccessVerdict};
use crate::provider_door::covers_port;
use crate::requires::requires_aliases::ReexportAliases;
use crate::violation::{Cited, Violation};

#[derive(Default)]
pub(super) struct UsesAudit {
    pub(super) held_uses: HashMap<String, &'static str>,
    decisions: Vec<AccessDecision>,
}

impl UsesAudit {
    pub(super) fn hold_comp(&mut self, comp: &Component, reason: &'static str) {
        self.held_uses
            .entry(comp.label().as_text().to_owned())
            .or_insert(reason);
    }

    pub(super) fn hold_profile(&mut self, model: &Model, graph: &Graph, reason: &'static str) {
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

    pub(super) fn push_undecided(
        &mut self,
        rule_id: &str,
        source: &Component,
        target: Option<&Component>,
        ev: &[String],
        reason: &'static str,
    ) {
        self.hold_comp(source, reason);
        self.decisions.push(AccessDecision {
            rule: rule_id.to_owned(),
            verdict: AccessVerdict::Undecided,
            fact_id: None,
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

    pub(super) fn record_member(
        &mut self,
        rule_id: &str,
        model: &Model,
        symbols: &Symbols,
        aliases: &ReexportAliases,
        (source, target): (&Component, &Component),
        (member, owner_entity, ev): (&SymbolEntity, &SymbolEntity, &[String]),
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
        self.decisions.push(AccessDecision {
            rule: rule_id.to_owned(),
            verdict: AccessVerdict::Covered,
            fact_id: None,
            evidence: ev.to_vec(),
            source_component: source.label().as_text().to_owned(),
            target_component: target.label().as_text().to_owned(),
            observed_binding: Some(binding),
            contract_declaration: Some(super::grant_declaration(source, target)),
            granted_operation: granted_op,
            reason: None,
            uses_constrained,
        });
    }

    pub(super) fn record_nonmember(
        &mut self,
        rule_id: &str,
        model: &Model,
        symbols: &Symbols,
        aliases: &ReexportAliases,
        (source, target_id, ev): (&Component, &str, &[String]),
    ) {
        let Some(target) = requires_uses::entity_owner(model, symbols, target_id) else {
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
        let direct = covers_port(model, target, target_mod, sym) == Ok(true);
        let matched = if direct {
            super::find_req_match(source, target, |port| {
                port_matches(port, target_mod, Some(sym), true)
            })
        } else {
            None
        }
        .or_else(|| find_alias_req_match(source, target, model, aliases, &target_entity.name));
        let Some((granted_op, uses_constrained)) = matched else {
            return;
        };
        self.decisions.push(AccessDecision {
            rule: rule_id.to_owned(),
            verdict: AccessVerdict::Covered,
            fact_id: None,
            evidence: ev.to_vec(),
            source_component: source.label().as_text().to_owned(),
            target_component: target.label().as_text().to_owned(),
            observed_binding: Some(format!("{target_mod}:{sym}")),
            contract_declaration: Some(super::grant_declaration(source, target)),
            granted_operation: granted_op,
            reason: None,
            uses_constrained,
        });
    }
}

pub(super) fn check(
    rule_id: &str,
    model: &Model,
    crossings: &[Crossing<'_>],
    violations: &mut Vec<Violation>,
    holds: &mut Vec<Reason>,
    decisions: &mut Vec<AccessDecision>,
) {
    check_obligations(rule_id, model, crossings, violations, holds);
    let mut audit = requires_uses::check(rule_id, model, violations, holds);
    decisions.append(&mut audit.decisions);
    for d in decisions.iter_mut() {
        if d.verdict == AccessVerdict::Covered && d.uses_constrained {
            if let Some(reason) = audit.held_uses.get(&d.source_component) {
                d.verdict = AccessVerdict::Undecided;
                d.contract_declaration = None;
                d.granted_operation = None;
                d.reason = Some((*reason).to_owned());
            }
        }
    }
    let verdict_rank = |v: AccessVerdict| match v {
        AccessVerdict::Covered => 0u8,
        AccessVerdict::Undecided => 1u8,
    };
    decisions.sort_by(|a, b| {
        (
            a.rule.as_str(),
            verdict_rank(a.verdict),
            a.source_component.as_str(),
            a.target_component.as_str(),
            a.fact_id.as_deref().unwrap_or(""),
            &a.evidence,
            a.observed_binding.as_deref().unwrap_or(""),
            a.contract_declaration.as_deref().unwrap_or(""),
            a.granted_operation.as_deref().unwrap_or(""),
            a.reason.as_deref().unwrap_or(""),
        )
            .cmp(&(
                b.rule.as_str(),
                verdict_rank(b.verdict),
                b.source_component.as_str(),
                b.target_component.as_str(),
                b.fact_id.as_deref().unwrap_or(""),
                &b.evidence,
                b.observed_binding.as_deref().unwrap_or(""),
                b.contract_declaration.as_deref().unwrap_or(""),
                b.granted_operation.as_deref().unwrap_or(""),
                b.reason.as_deref().unwrap_or(""),
            ))
    });
    decisions.dedup();
}

pub(super) fn short_name_of(qualified: &str) -> &str {
    qualified.rsplit('.').next().unwrap_or(qualified)
}

pub(super) fn entity_module_of<'a>(symbols: &'a Symbols, entity_id: &str) -> Option<&'a str> {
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
) -> Option<(Option<String>, bool)> {
    super::find_req_match(source, target, |port| {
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
        let Some(op) = super::selector_match(
            req.through(),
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
        let alias_pub = req.effective_selectors().any(|port| {
            let Some((p_mod, p_sym)) = port.split_once(':') else {
                return false;
            };
            owner_of(model, p_mod).and_then(|c| model.component_by_id(c)) == Some(target)
                && covers_port(model, target, p_mod, p_sym) == Ok(true)
                && aliases.equivalent(&port.replacen(':', ".", 1), &owner_entity.name) == Some(true)
        });
        let published_ok = owner_mod
            .is_some_and(|m| covers_port(model, target, m, owner_short) == Ok(true))
            || alias_pub;
        return Some((op, !req.uses().is_empty(), published_ok));
    }
    None
}

fn check_obligations(
    rule_id: &str,
    model: &Model,
    crossings: &[Crossing<'_>],
    violations: &mut Vec<Violation>,
    holds: &mut Vec<Reason>,
) {
    let owners = model.module_owners();
    let mut owned_by_comp: HashMap<ComponentId, Vec<&str>> = HashMap::new();
    for (&module, &cid) in &owners {
        owned_by_comp.entry(cid).or_default().push(module);
    }

    for (source_id, source) in model.component_entries() {
        if source.lifecycle().is_some() {
            continue;
        }
        let Some(reqs) = source.requires() else {
            continue;
        };
        for req in reqs {
            if !req.required() {
                continue;
            }
            let Some(target) = model
                .component(req.component().as_text())
                .and_then(|id| model.component_by_id(id))
            else {
                continue;
            };
            if target.lifecycle().is_some() || has_observed_usage(model, crossings, source, target)
            {
                continue;
            }
            let source_mods = owned_by_comp.get(&source_id).map_or(&[][..], Vec::as_slice);
            if consumer_coverage_complete(model, source_id, source_mods) {
                violations.push(obligation_violation(
                    rule_id,
                    model,
                    source,
                    target,
                    source_mods.first().copied(),
                ));
            } else {
                holds.push(
                    Cause::Receipt("consumer coverage is incomplete for required grant").into(),
                );
            }
        }
    }
}

fn obligation_violation(
    rule_id: &str,
    model: &Model,
    source: &Component,
    target: &Component,
    first_mod: Option<&str>,
) -> Violation {
    let evidence = first_mod
        .and_then(|m| model.graph().module_rows().find(|(_, r)| r.name() == m))
        .map(|(_, r)| vec![r.evidence().to_owned()])
        .unwrap_or_default();
    Violation::Unrequired {
        id: stable_id(
            "VIO",
            &[
                Part::Text(rule_id),
                Part::Text(source.label().as_text()),
                Part::Text(target.label().as_text()),
                Part::Text("obligation"),
            ],
        ),
        rule: rule_id.to_owned(),
        cited: Cited {
            possible: false,
            import: format!(
                "obligation:{}:{}",
                source.label().as_text(),
                target.label().as_text()
            ),
            source_module: first_mod
                .unwrap_or_else(|| source.label().as_text())
                .to_owned(),
            target_module: target.label().as_text().to_owned(),
            source_component: Some(source.label().as_text().to_owned()),
            target_component: Some(target.label().as_text().to_owned()),
            evidence,
        },
        source_component: source.label().as_text().to_owned(),
        target_component: target.label().as_text().to_owned(),
        has_grant: true,
        symbol: Some("required obligation: zero observed usage".to_owned()),
    }
}

fn has_observed_usage(
    model: &Model,
    crossings: &[Crossing<'_>],
    source: &Component,
    target: &Component,
) -> bool {
    if crossings
        .iter()
        .any(|c| c.source.id() == source.id() && c.target.id() == target.id())
        || model
            .observed_crossings()
            .any(|o| o.source.id() == source.id() && o.target.id() == target.id())
    {
        return true;
    }
    model.graph().evidence_all().into_iter().any(|graph| {
        let Some(symbols) = model.profile_symbols(graph) else {
            return false;
        };
        symbols.edges().iter().any(|edge| {
            let Some(tid) = edge.target.as_deref() else {
                return false;
            };
            requires_uses::entity_owner(model, symbols, &edge.source)
                .is_some_and(|c| c.id() == source.id())
                && requires_uses::entity_owner(model, symbols, tid)
                    .is_some_and(|c| c.id() == target.id())
        })
    })
}

fn consumer_coverage_complete(model: &Model, source_id: ComponentId, source_mods: &[&str]) -> bool {
    if source_mods.is_empty()
        || model
            .pairs()
            .iter()
            .any(|pg| pg.owners[0] == Some(source_id))
    {
        return false;
    }
    let mod_set: HashSet<&str> = source_mods.iter().copied().collect();
    let mut graphs: Vec<&Graph> = source_mods
        .iter()
        .filter_map(|m| model.graph().evidence_of(m))
        .collect();
    if graphs.is_empty() {
        graphs = model.graph().evidence_all();
    }
    graphs
        .into_iter()
        .all(|graph| profile_complete_for(model, graph, &mod_set))
}

fn profile_complete_for(model: &Model, graph: &Graph, mod_set: &HashSet<&str>) -> bool {
    if !graph.observed().inventory_complete() || !graph.incomplete().is_empty() {
        return false;
    }
    let has_gap = graph.coverage_gaps().iter().any(|gap| {
        gap.whole
            || gap.module.as_deref().is_some_and(|m| mod_set.contains(m))
            || gap.source.as_deref().is_some_and(|m| mod_set.contains(m))
    });
    if has_gap {
        return false;
    }
    let unresolved = graph
        .unresolved_imports()
        .iter()
        .any(|u| mod_set.contains(u.source.as_str()))
        || graph
            .macro_bodies()
            .iter()
            .any(|(m, _)| mod_set.contains(m.as_str()));
    if unresolved {
        return false;
    }
    if !graph.observed().analysis().written_sites_required {
        return true;
    }
    let Some(doors) = graph.written_doors() else {
        return false;
    };
    doors.complete()
        && doors.unavailable().is_none()
        && !doors.missing_owner(model)
        && !doors
            .unresolved()
            .any(|(_, imp)| mod_set.contains(imp.source_module()))
}
