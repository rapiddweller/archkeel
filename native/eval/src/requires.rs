// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The requires judgment of each crossing and its published type route (AD-2080).

use std::collections::HashMap;

use archkeel_contract::{CompleteRequires, Component, Contract, Rule, RuleKind};
use archkeel_facts::envelope::LimitSupport;

use archkeel_model::{in_scope, owner_of, ComponentId, Graph, Import, Model, OwnedImport, PairGap};

use crate::crossing::Crossing;
use crate::provider_door::{covers_port, import_publication, published_names, published_path};

pub(super) fn has_grant(source: &Component, target: &Component) -> bool {
    grant_covers(source, target, |_| Some(true)) == Some(true)
}

pub(super) fn has_grants(source: &Component) -> bool {
    source.requires().iter().flatten().next().is_some()
}

fn symbol_port(source: &Component, target: &Component) -> bool {
    source.requires().iter().flatten().any(|entry| {
        entry.component() == target.label()
            && entry
                .through()
                .iter()
                .any(|port| port.as_text().contains(':'))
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
    let mut ports = source.requires().iter().flatten().flat_map(|e| e.through());
    ports.any(|port| {
        let at = port.as_text().split_once(':');
        at.is_some_and(|(published, _)| in_scope(module, published))
    })
}

fn reexported(source: &Component, model: &Model, reexports: &[(&str, &str)], module: &str) -> bool {
    let covers = |facade: &str| {
        let owner = owner_of(model.components(), facade).and_then(|id| model.component_by_id(id));
        owner.map_or_else(
            || has_grants(source),
            |provider| {
                grant_covers(source, provider, |port| {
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
    let components = model.components();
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
            .or_insert_with(|| owner_of(components, module))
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
        let named = import.symbols_known()
            && (!import.under_type_checking() || import.symbol().is_none())
            && import.symbol() != Some("*");
        let (module, symbol) = (import.target_module(), import.symbol());
        let grant = grant_covers(source, target, |port| {
            port_matches(port, module, symbol, named)
        });
        let public = import_publication(model, target, import, false).ok();
        let mut permission = both(grant, public);
        let assess = |publisher, module, symbol| {
            let publisher = components.get(publisher)?;
            let grant = grant_covers(source, publisher, |port| {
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
        });
    }
    found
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

/// Whether a requirement covers a known import or a possible edge without a proven symbol.
fn grant_covers(
    source: &Component,
    target: &Component,
    mut assess: impl FnMut(&str) -> Option<bool>,
) -> Option<bool> {
    let mut undecided = false;
    for entry in source
        .requires()
        .iter()
        .flatten()
        .filter(|entry| entry.component() == target.label())
    {
        if entry.through().is_empty() {
            return Some(true);
        }
        for port in entry.through() {
            match assess(port.as_text()) {
                Some(true) => return Some(true),
                Some(false) => {}
                None => undecided = true,
            }
        }
    }
    (!undecided).then_some(false)
}

pub(super) fn permits_written(
    caller: &Component,
    provider: &Component,
    module: &str,
    name: Option<&str>,
    prefix: bool,
    exposed: bool,
) -> bool {
    if published_path(provider, module, name, false, exposed) {
        return grant_covers(caller, provider, |port| {
            if prefix && name.is_none() && port.contains(':') {
                return Some(port.split_once(':').is_some_and(|(at, _)| at == module));
            }
            if name.is_some() && !exposed && !port.contains(':') {
                return Some(false);
            }
            port_matches(port, module, name, true)
        }) == Some(true);
    }
    // At a prefix, the publication and the grant must name the same path.
    prefix
        && name.is_none()
        && published_names(provider, module).any(|published| {
            grant_covers(caller, provider, |port| {
                port_matches(port, module, Some(published), true)
            }) == Some(true)
        })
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
                && grant_covers(source, target, |port| {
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
                grant_covers(source, target, |_| Some(false)) == Some(true)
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
/// `_required_port_assessment`: a module prefix, or an exact `module:symbol` port.
fn port_matches(port: &str, module: &str, symbol: Option<&str>, known: bool) -> Option<bool> {
    let Some((port_module, port_symbol)) = port.split_once(':') else {
        return Some(in_scope(module, port));
    };
    if module != port_module {
        Some(false)
    } else {
        known.then_some(symbol == Some(port_symbol))
    }
}
