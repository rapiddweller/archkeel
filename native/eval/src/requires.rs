// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The requires judgment of each crossing and its published type route (AD-2080).

use std::collections::HashMap;

use archkeel_contract::{CompleteRequires, Component, Contract, Rule, RuleKind};
use archkeel_facts::envelope::LimitSupport;

use archkeel_model::{in_scope, owner_of, ComponentId, Import, Model, OwnedImport, PairGap};

use crate::crossing::Crossing;
use crate::interface_written::published_path;
use crate::provider_door::{covers_port, import_publication};

fn symbol_port(source: &Component, target: &Component) -> bool {
    source.requires().iter().flatten().any(|entry| {
        entry.component() == target.label()
            && entry.through().iter().any(|p| p.as_text().contains(':'))
    })
}

/// A possible publication route withholds a decision on the selected impl (AD-1136, #2069).
fn may_publish(
    source: &Component,
    target: &Component,
    module: &str,
    (model, reexports): (&Model, &[(&str, &str)]),
) -> bool {
    let mut entries = source.requires().iter().flatten();
    entries.any(|e| e.component() == target.label())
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
    let entries: Vec<_> = source.requires().iter().flatten().collect();
    let covers = |facade: &str| {
        let owner = owner_of(model.components(), facade).and_then(|id| model.component_by_id(id));
        entries.iter().any(|e| {
            let ports = e.through();
            let named = owner.is_some_and(|o| o.label() == e.component());
            (ports.is_empty() && named)
                || ports.iter().any(|p| {
                    let at = p.as_text().split_once(':').map_or(p.as_text(), |(m, _)| m);
                    in_scope(facade, at)
                })
        })
    };
    // A facade can re-export through another facade: follow the chain until no module is added.
    let mut reached = vec![module];
    let mut next = 0;
    while let Some(&target) = reached.get(next) {
        next += 1;
        for (facade, _) in reexports.iter().filter(|(_, t)| *t == target) {
            if !reached.contains(facade) {
                reached.push(facade);
            }
        }
    }
    reached.iter().skip(1).any(|facade| covers(facade))
}

/// Each import between owned components and the grant that covers it, in reply order.
///
/// Without the symbol feature a profile does not judge an import whose target has a `through`
/// entry with a symbol (`dependency_symbols` is false): the import is left out, and the profile
/// limit of the scope proof (`limits.rs`) names such an entry. Without a statement of the
/// collector it holds the whole run; with a stated `Unsupported` it holds each `complete_requires`
/// rule (AD-500).
pub(crate) fn crossings<'m>(model: &'m Model, rule: &CompleteRequires) -> Vec<Crossing<'m>> {
    if let Some(doors) = model.graph().written_doors() {
        return crate::requires_written::crossings(model, doors);
    }
    if model.graph().observed().analysis().written_sites_required {
        return Vec::new();
    }
    let components = model.components();
    let all = model.graph().imports().iter().filter(|i| i.is_reexport());
    let reexports: Vec<_> = all
        .map(|i| (i.source_module(), i.target_module()))
        .collect();
    // `dependency_symbols`: a profile judges symbol ports only with the symbol feature
    // (`check/evaluation/evaluate.py:1061`).
    let observed = model.graph().observed();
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
pub(super) fn grant_covers(
    source: &Component,
    target: &Component,
    mut assess: impl FnMut(&str) -> Option<bool>,
) -> Option<bool> {
    let entries = source
        .requires()
        .iter()
        .flatten()
        .filter(|entry| entry.component() == target.label());
    let mut undecided = false;
    for entry in entries {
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
pub fn pair_dropped(model: &Model, gap: &PairGap) -> bool {
    use archkeel_contract::CycleLevel;
    use archkeel_facts::profile_traits::PairGapDrop;
    let contract = model.contract();
    if model.graph().observed().analysis().pair_gap_drop != PairGapDrop::Allowed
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
pub(crate) fn port_matches(
    port: &str,
    module: &str,
    symbol: Option<&str>,
    known: bool,
) -> Option<bool> {
    let Some((port_module, port_symbol)) = port.split_once(':') else {
        return Some(in_scope(module, port));
    };
    if module != port_module {
        Some(false)
    } else {
        known.then_some(symbol == Some(port_symbol))
    }
}

/// True when a selected impl is undecided: a port of its component can publish the type (AD-1136, #2069).
pub(crate) fn published_impl(found: &[Crossing<'_>]) -> bool {
    let selected = |c: &Crossing<'_>| c.permission.is_none() && c.import.selected_impl();
    found.iter().any(selected)
}
