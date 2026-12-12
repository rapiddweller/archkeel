// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The requires judgment of each crossing and its published type route (AD-2080).

use std::collections::HashMap;

use archkeel_contract::{CompleteRequires, Component, Contract, Rule, RuleKind};
use archkeel_facts::envelope::LimitSupport;

use archkeel_model::{
    in_scope, owner_of, ComponentId, Graph, Import, InterfaceGap, Model, OwnedImport, PairGap,
};

use crate::crossing::{
    any_covered, grant_covers, has_grants, port_matches, published_path, Crossing,
};
use crate::provider_door::{covers_port, import_publication};
use crate::violation::Violation;

#[path = "requires_aliases.rs"]
pub(crate) mod requires_aliases;
#[path = "requires_grants.rs"]
mod requires_grants;

pub(super) fn has_grant(source: &Component, target: &Component) -> bool {
    source.requires().iter().flatten().any(|entry| {
        entry.component() == target.label() && entry.effective_selectors().next().is_some()
    })
}

/// A guarded import can prove its written name without proving its runtime origin.
pub(super) fn known_port_name(import: &Import) -> bool {
    use archkeel_facts::vocab::RouteWithheld;
    import.symbols_known()
        && import.symbol() != Some("*")
        && (!import.under_type_checking()
            || import.symbol().is_none()
            || import.written_binding() == Some(true)
                && (import.route_complete()
                    || matches!(
                        import.route_withheld().0,
                        Some((RouteWithheld::TypeCheckingReexport, _))
                    )))
}

fn symbol_port(source: &Component, target: &Component) -> bool {
    source.requires().iter().flatten().any(|entry| {
        entry.component() == target.label()
            && entry.effective_selectors().any(|port| port.contains(':'))
    })
}

/// A possible publication route withholds a decision on the selected impl (AD-1136, #2069).
fn may_publish(
    source: &Component,
    target: &Component,
    module: &str,
    (model, reexports): (&Model, &[(&str, &str)]),
) -> bool {
    has_grant(source, target)
        || symbol_port_above(source, module)
        || reexported(source, model, reexports, module)
}

fn symbol_port_above(source: &Component, module: &str) -> bool {
    let mut ports = source
        .requires()
        .iter()
        .flatten()
        .flat_map(|e| e.effective_selectors());
    ports.any(|port| {
        let at = port.split_once(':');
        at.is_some_and(|(published, _)| in_scope(module, published))
    })
}

fn reexported(source: &Component, model: &Model, reexports: &[(&str, &str)], module: &str) -> bool {
    let covers = |facade: &str| {
        let owner = owner_of(model, facade).and_then(|id| model.component_by_id(id));
        owner.map_or_else(
            || has_grants(source),
            |provider| {
                grant_covers(model, source, provider, None, |port| {
                    let module = port.split_once(':').map_or(port, |(module, _)| module);
                    Some(in_scope(facade, module))
                }) == Some(true)
            },
        )
    };
    Graph::reexport_facades(module, reexports).any(covers)
}

/// Each import between owned components and the grant that covers it, in reply order.
///
/// Without the symbol feature a profile does not judge an import whose target has a `through`
/// entry with a symbol (`dependency_symbols` is false): the import is left out, and the profile
/// limit of the scope proof (`limits.rs`) names such an entry. Without a statement of the
/// collector it holds the whole run; with a stated `Unsupported` it holds each `complete_requires`
/// rule (AD-500).
pub(crate) fn crossings<'m>(model: &'m Model, rule: &CompleteRequires) -> Vec<Crossing<'m>> {
    model
        .graph()
        .evidence_all()
        .into_iter()
        .flat_map(|evidence| profile_crossings(model, rule, evidence))
        .collect()
}

/// The crossings of the modules of ONE profile, from the evidence of that profile: its written doors, or its imports.
fn profile_crossings<'m>(
    model: &'m Model,
    rule: &CompleteRequires,
    evidence: &'m Graph,
) -> Vec<Crossing<'m>> {
    if let Some(doors) = evidence.written_doors() {
        return crate::requires_written::crossings(model, doors);
    }
    if evidence.observed().analysis().written_sites_required {
        return Vec::new();
    }
    let all = model.graph().imports().iter().filter(|i| i.is_reexport());
    let reexports: Vec<_> = all
        .map(|i| (i.source_module(), i.target_module()))
        .collect();
    // `dependency_symbols`: a profile judges symbol ports only with the symbol feature
    // (`check/evaluation/evaluate.py:1061`).
    let observed = evidence.observed();
    let symbols = observed.symbol_feature()
        || observed
            .profile_limits()
            .is_some_and(|limits| limits.dependency_symbols == LimitSupport::Supported);
    let mut owners: HashMap<&str, Option<ComponentId>> = HashMap::new();
    let mut owner = |module: &'m str| {
        *owners
            .entry(module)
            .or_insert_with(|| owner_of(model, module))
    };
    let mut found = Vec::new();
    for OwnedImport {
        import,
        source,
        target,
    } in model.observed_crossings()
    {
        if !crate::profiles::in_profile(model, evidence, import.source_module()) {
            continue;
        }
        if import.under_type_checking() && !rule.include_type_checking() {
            continue;
        }
        if !symbols && symbol_port(source, target) {
            continue;
        }
        let named = known_port_name(import);
        let (module, symbol) = (import.target_module(), import.symbol());
        let operation = import.binding_operation();
        let mut grant = grant_covers(model, source, target, operation, |port| {
            port_matches(port, module, symbol, named)
        });
        if grant != Some(true) && named && import.route_complete() {
            grant = any_covered([
                grant,
                reexport_hop_granted(import, source, target, model, &mut owner),
            ]);
        }
        let publication = import_publication(model, target, import, false);
        let public = publication.ok();
        if grant == Some(false)
            && public.is_none()
            && import.incomplete_item_route()
            && has_target_grant(
                source,
                target,
                publication == Err(InterfaceGap::ConstantPublicationRoute),
            )
        {
            grant = None;
        }
        let mut permission = both(grant, public);
        let assess = |publisher, module, symbol| {
            let publisher = model.component_by_id(publisher)?;
            let grant = grant_covers(model, source, publisher, operation, |port| {
                port_matches(port, module, Some(symbol), symbols)
            });
            let public = covers_port(model, publisher, module, symbol).ok();
            both(grant, public)
        };
        if permission != Some(true) && import.selected_impl() {
            if let Some(port) = operand_port(import, &mut owner, (source, target), model, assess) {
                permission = port;
            } else if permission == Some(false)
                && may_publish(source, target, module, (model, &reexports))
            {
                permission = None;
            }
        }
        found.push(Crossing {
            import,
            source,
            target,
            permission,
            written_cause: None,
            from_written_doors: false,
        });
    }
    found
}

fn reexport_hop_granted<'a>(
    import: &'a Import,
    source: &Component,
    target: &Component,
    model: &Model,
    owner: &mut impl FnMut(&'a str) -> Option<ComponentId>,
) -> Option<bool> {
    let routes = import
        .reexport_chain()
        .iter()
        .filter_map(|hop| hop.rsplit_once('.'))
        .filter(|(module, _)| {
            owner(module).and_then(|id| model.component_by_id(id)) == Some(target)
        });
    any_covered(routes.map(|(module, name)| {
        grant_covers(model, source, target, import.binding_operation(), |port| {
            port_matches(port, module, Some(name), true)
        })
    }))
}

fn has_target_grant(source: &Component, target: &Component, constant: bool) -> bool {
    source.requires().iter().flatten().any(|entry| {
        entry.component() == target.label()
            && if constant {
                !entry.constant_bindings().is_empty()
            } else {
                entry.effective_selectors().next().is_some() || !entry.uses().is_empty()
            }
    })
}

fn both(grant: Option<bool>, public: Option<bool>) -> Option<bool> {
    match (grant, public) {
        (Some(false), _) | (_, Some(false)) => Some(false),
        (Some(true), Some(true)) => Some(true),
        _ => None,
    }
}

/// The first crossing is the actual port. The last hop must belong to the owner of the impl.
/// A located port can still lack the symbol evidence for a grant.
fn operand_port<'a>(
    import: &'a Import,
    owner: &mut impl FnMut(&'a str) -> Option<ComponentId>,
    (source, implementation): (&Component, &Component),
    model: &Model,
    grant: impl FnOnce(ComponentId, &'a str, &'a str) -> Option<bool>,
) -> Option<Option<bool>> {
    if !import.route_complete() {
        return None;
    }
    let chain = import.reexport_chain();
    let (definition, _) = chain.last()?.rsplit_once('.')?;
    if model.component_by_id(owner(definition)?)? != implementation {
        return Some(Some(false));
    }
    for hop in chain {
        let (module, symbol) = hop.rsplit_once('.')?;
        let publisher = owner(module)?;
        if model.component_by_id(publisher)? != source {
            return Some(grant(publisher, module, symbol));
        }
    }
    None
}

/// Whether an observed pair gap cannot change the decision of `complete_requires`.
pub(crate) fn pair_permitted(model: &Model, gap: &PairGap) -> bool {
    let [Some(source), Some(target)] = gap
        .owners
        .map(|owner| owner.and_then(|id| model.component_by_id(id)))
    else {
        return false;
    };
    gap.observed
        && (source == target
            || (gap.no_name_route
                && published_path(target, &gap.target, None, false, false)
                && grant_covers(model, source, target, None, |port| {
                    port_matches(port, &gap.target, None, false)
                }) == Some(true)))
}

/// Keep the legacy coverage category. This does not discharge a rule's hold.
pub(crate) fn pair_dropped(model: &Model, gap: &PairGap) -> bool {
    use archkeel_contract::CycleLevel;
    use archkeel_facts::profile_traits::PairGapDrop;
    let contract = model.contract();
    if gap.execution
        || model
            .graph()
            .analysis_of(&gap.source)
            .is_none_or(|analysis| analysis.pair_gap_drop != PairGapDrop::Allowed)
        || named(contract, [&gap.source, &gap.target])
        || contract.rules().iter().any(|rule| {
            matches!(rule, Rule::NoComponentCycles(cycle)
            if match cycle.level() {
                CycleLevel::Module => gap.module_cycle.is_some(),
                CycleLevel::Component => gap.component_cycle.is_some(),
            })
        })
    {
        return false;
    }
    let [Some(from), Some(to)] = gap.owners else {
        return false;
    };
    from == to
        || model
            .component_by_id(from)
            .zip(model.component_by_id(to))
            .is_some_and(|(source, target)| {
                grant_covers(model, source, target, None, |_| Some(false)) == Some(true)
            })
}

fn named(contract: &Contract, ends: [&String; 2]) -> bool {
    contract.rules().iter().any(|rule| {
        let names: Vec<&str> = match rule {
            Rule::ForbiddenDependency(rule) => [rule.source(), rule.target()]
                .into_iter()
                .chain(rule.allowed_sources())
                .map(|s| s.as_text())
                .collect(),
            Rule::SiblingIsolation(rule) => rule.members().iter().map(|s| s.as_text()).collect(),
            other => return !EDGE_FREE.contains(&archkeel_contract::kind_of(other)),
        };
        names.iter().any(|name| {
            ends.iter()
                .any(|end| in_scope(end, name) || in_scope(name, end))
        })
    })
}

const EDGE_FREE: &[RuleKind] = &[
    RuleKind::CompleteAssignment,
    RuleKind::CompleteExternalScope,
    RuleKind::CompleteRequires,
    RuleKind::ExternalDependencyScope,
    RuleKind::ForbiddenConstruct,
    RuleKind::RootLayout,
    RuleKind::NoComponentCycles,
];

pub(crate) fn check_grants(
    rule_id: &str,
    model: &Model,
    crossings: &[Crossing<'_>],
    violations: &mut Vec<Violation>,
    holds: &mut Vec<archkeel_model::Reason>,
    decisions: &mut Vec<crate::decide::AccessDecision>,
) {
    requires_grants::check(rule_id, model, crossings, violations, holds, decisions);
}

#[cfg(test)]
#[path = "requires_uses_tests.rs"]
mod uses_tests;

#[cfg(test)]
#[path = "requires_reexport_tests.rs"]
mod reexport_tests;

#[cfg(test)]
#[path = "requires_reexport_ambiguous_tests.rs"]
mod reexport_ambiguous_tests;

#[cfg(test)]
mod access_decision_tests {
    use super::uses_tests::{eval_python_requires, push_python_provider_symbols, push_ref_edge};
    use crate::decide::AccessVerdict;
    use crate::evidence_scope_tests::add_import;
    use archkeel_facts::envelope::{Reply, Target};
    use archkeel_facts::ids::{EvidenceId, FactId, ModuleName};
    use archkeel_facts::sections::Section;
    use archkeel_facts::vocab::Status;
    use serde_json::json;

    fn add_ping_import(reply: &mut Reply) {
        add_import(
            reply,
            "IMP-1",
            "EVD-IMP-1",
            "app/consumer/__init__.py",
            "app.consumer",
            "app.provider",
            "app",
            Target::Local {
                import_id: FactId::new("IMP-1"),
                module: ModuleName::new("app.provider"),
                file: "app/provider/__init__.py".to_owned(),
                runtime_file: None,
                declaration_file: None,
            },
        );
        if let Some(Section::Imports(list)) = reply
            .facts
            .sections
            .iter_mut()
            .find(|s| matches!(s, Section::Imports(_)))
        {
            if let Some(archkeel_facts::sections::ImportFact::Import(d)) =
                list.last_mut().map(|r| &mut r.data)
            {
                d.symbol = Some("ping".to_owned());
                d.symbols_known = true;
                d.reexport_chain = Some(vec!["app.provider.ping".to_owned()]);
            }
        }
    }

    #[test]
    fn emits_covered_access_decision_with_declaration_and_granted_operation() {
        let reqs = json!([{
            "component": "provider",
            "rationale": "Call ping.",
            "through": ["api.ping"]
        }]);
        let outcomes = eval_python_requires(reqs, |reply| {
            add_ping_import(reply);
            push_python_provider_symbols(reply);
            push_ref_edge(reply, "REF-unres", None, Status::Unresolved);
        });
        let req = outcomes.iter().find(|o| o.rule() == "REQ");
        let decisions = req.map_or(&[][..], |o| o.access_decisions());
        let covered: Vec<_> = decisions
            .iter()
            .filter(|d| d.verdict == AccessVerdict::Covered)
            .collect();
        assert!(!covered.is_empty());
        assert!(covered.iter().all(|d| {
            d.contract_declaration.as_deref() == Some("component:consumer#requires.provider")
                && d.granted_operation.as_deref() == Some("api.ping")
        }));
    }

    #[test]
    fn an_unresolved_member_holds_the_rule_and_only_shared_import_evidence() {
        let reqs = json!([{
            "component": "provider",
            "rationale": "Read Order.total.",
            "through": ["api.ping"],
            "uses": [{"type": "Order", "members": ["total"]}]
        }]);
        for (reference_evidence, expected_import) in [
            ("EVD-FILE-c", AccessVerdict::Covered),
            ("EVD-IMP-1", AccessVerdict::Undecided),
        ] {
            let outcomes = eval_python_requires(reqs.clone(), |reply| {
                add_ping_import(reply);
                push_python_provider_symbols(reply);
                push_ref_edge(reply, "REF-unres", None, Status::Unresolved);
                let reference = reply
                    .facts
                    .sections
                    .iter_mut()
                    .find_map(|section| match section {
                        Section::References(rows) => rows.last_mut(),
                        _ => None,
                    })
                    .expect("reference");
                reference.evidence_ids = vec![EvidenceId::new(reference_evidence)];
            });
            assert_eq!(crate::tree_tests::verdict(&outcomes, "REQ").0, "UNKNOWN");
            let decisions = outcomes
                .iter()
                .find(|o| o.rule() == "REQ")
                .expect("rule")
                .access_decisions();
            let import = decisions
                .iter()
                .find(|d| d.fact_id.as_deref() == Some("IMP-1"))
                .expect("import");
            assert_eq!(import.verdict, expected_import);
            assert_eq!(
                (&*import.source_component, &*import.target_component),
                ("consumer", "provider")
            );
            let reference = decisions
                .iter()
                .find(|d| d.fact_id.as_deref() == Some("REF-unres"))
                .expect("reference");
            assert_eq!(reference.verdict, AccessVerdict::Undecided);
            assert_eq!(reference.source_component, "consumer");
            assert!(reference.target_component.is_empty());
            assert_eq!(reference.evidence, [reference_evidence]);
        }
    }
}
