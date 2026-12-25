// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The requires judgment of each crossing and its published type route (AD-2080).

use archkeel_contract::{CompleteRequires, Component, Contract, Rule};
use archkeel_facts::envelope::LimitSupport;

use archkeel_model::{
    in_scope, owner_of, Graph, Import, InterfaceGap, Model, OwnedImport, PairGap,
};

use crate::crossing::{
    any_covered, covers_port, grant_covers, has_grant, has_grants, published_path, Crossing,
    PortQuery,
};
use crate::provider_door::import_publication;
use crate::violation::Violation;

#[path = "requires_aliases.rs"]
pub(crate) mod requires_aliases;
#[path = "requires_grants.rs"]
pub(crate) mod requires_grants;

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
                grant_covers(model, source, provider, None, PortQuery::Facade(facade)) == Some(true)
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
        let mut found = crate::requires_written::crossings(model, doors);
        found.extend(undeclared(model, evidence));
        return found;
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
        let mut grant = grant_covers(
            model,
            source,
            target,
            operation,
            PortQuery::Import(module, symbol, named),
        );
        if grant != Some(true) && named && import.route_complete() {
            grant = any_covered([grant, reexport_hop_granted(import, source, target, model)]);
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
        if permission != Some(true) && import.selected_impl() {
            if let Some(port) = operand_port(import, source, target, model, symbols) {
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
            permission: crate::crossing::Permission::Checked(permission),
            written_cause: None,
            from_written_doors: false,
        });
    }
    found
}

/// The written imports that the graph holds in place of missing compiler facts. One is a violation
/// when the source has no `requires` entry for the target: no other fact can supply the right. An
/// entry leaves the import to the compiler, because only that binds the used item.
fn undeclared<'m>(model: &'m Model, evidence: &'m Graph) -> impl Iterator<Item = Crossing<'m>> {
    model
        .observed_crossings()
        .filter(|owned| {
            owned.import.written_binding() == Some(true)
                && crate::profiles::in_profile(model, evidence, owned.import.source_module())
                && !(owned.source.requires().iter().flatten())
                    .any(|entry| entry.component() == owned.target.label())
        })
        .map(|owned| Crossing {
            import: owned.import,
            source: owned.source,
            target: owned.target,
            permission: crate::crossing::Permission::Checked(Some(false)),
            written_cause: None,
            from_written_doors: true,
        })
}

fn reexport_hop_granted(
    import: &Import,
    source: &Component,
    target: &Component,
    model: &Model,
) -> Option<bool> {
    let routes = import
        .reexport_chain()
        .iter()
        .filter_map(|hop| hop.rsplit_once('.'))
        .filter(|(module, _)| {
            owner_of(model, module).and_then(|id| model.component_by_id(id)) == Some(target)
        });
    any_covered(routes.map(|(module, name)| {
        grant_covers(
            model,
            source,
            target,
            import.binding_operation(),
            PortQuery::Import(module, Some(name), true),
        )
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
fn operand_port(
    import: &Import,
    source: &Component,
    implementation: &Component,
    model: &Model,
    symbols: bool,
) -> Option<Option<bool>> {
    if !import.route_complete() {
        return None;
    }
    let chain = import.reexport_chain();
    let (definition, _) = chain.last()?.rsplit_once('.')?;
    if model.component_by_id(owner_of(model, definition)?)? != implementation {
        return Some(Some(false));
    }
    for hop in chain {
        let (module, symbol) = hop.rsplit_once('.')?;
        let publisher = model.component_by_id(owner_of(model, module)?)?;
        if publisher != source {
            let grant = grant_covers(
                model,
                source,
                publisher,
                import.binding_operation(),
                PortQuery::Import(module, Some(symbol), symbols),
            );
            let public = covers_port(model, publisher, module, symbol).ok();
            return Some(both(grant, public));
        }
    }
    None
}

/// Whether an observed pair gap cannot change the decision of `complete_requires`.
pub(crate) fn pair_permitted(model: &Model, gap: &PairGap) -> bool {
    let [Some(source), Some(target)] = gap
        .owners()
        .map(|owner| owner.and_then(|id| model.component_by_id(id)))
    else {
        return false;
    };
    gap.observed()
        && (source == target
            || (gap.no_name_route()
                && published_path(target, gap.target(), None, false, false)
                && grant_covers(
                    model,
                    source,
                    target,
                    None,
                    PortQuery::Import(gap.target(), None, false),
                ) == Some(true)))
}

/// Keep the legacy coverage category. This does not discharge a rule's hold.
pub(crate) fn pair_dropped(model: &Model, gap: &PairGap) -> bool {
    use archkeel_contract::CycleLevel;
    use archkeel_facts::profile_traits::PairGapDrop;
    let contract = model.contract();
    if gap.execution()
        || model
            .graph()
            .analysis_of(gap.source())
            .is_none_or(|analysis| analysis.pair_gap_drop != PairGapDrop::Allowed)
        || named(contract, [gap.source(), gap.target()])
        || crate::selection::binding_written(contract).any(|rule| {
            matches!(rule, Rule::NoComponentCycles(cycle)
            if match cycle.level() {
                CycleLevel::Module => gap.module_cycle().is_some(),
                CycleLevel::Component => gap.component_cycle().is_some(),
            })
        })
    {
        return false;
    }
    let [Some(from), Some(to)] = gap.owners() else {
        return false;
    };
    // A gap without a path cannot prove any cross-component grant.
    from == to
}

fn named(contract: &Contract, ends: [&str; 2]) -> bool {
    crate::selection::binding_written(contract).any(|rule| {
        let names: Vec<&str> = match rule {
            Rule::ForbiddenDependency(rule) => [rule.source(), rule.target()]
                .into_iter()
                .chain(rule.allowed_sources())
                .map(|s| s.as_text())
                .collect(),
            Rule::SiblingIsolation(rule) => rule.members().iter().map(|s| s.as_text()).collect(),
            Rule::ForbiddenConstruct(_)
            | Rule::ExternalDependencyScope(_)
            | Rule::CompleteAssignment(_)
            | Rule::RootLayout(_)
            | Rule::CompleteExternalScope(_)
            | Rule::CompleteRequires(_)
            | Rule::NoComponentCycles(_) => return false,
            Rule::Limit(_)
            | Rule::LayerOrder(_)
            | Rule::InterfaceBoundary(_)
            | Rule::UnusedPublic(_)
            | Rule::SignatureConformity(_) => return true,
        };
        names.iter().any(|name| {
            ends.iter()
                .any(|end| in_scope(end, name) || in_scope(name, end))
        })
    })
}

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
#[path = "../tests/unit/requires_uses_tests.rs"]
mod uses_tests;

#[cfg(test)]
#[path = "../tests/unit/requires_reexport_tests.rs"]
mod reexport_tests;

#[cfg(test)]
#[path = "../tests/unit/requires_reexport_ambiguous_tests.rs"]
mod reexport_ambiguous_tests;

#[cfg(test)]
#[path = "../tests/unit/requires_access_decision_tests.rs"]
mod access_decision_tests;
