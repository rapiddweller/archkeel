// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The requires judgement of each crossing and its published type route (AD-2080).

use std::collections::HashMap;

use archkeel_contract::{CompleteRequires, Component};
use archkeel_facts::envelope::LimitSupport;

use crate::direction_types::Crossing;
use crate::ids::ComponentId;
use crate::imports::Import;
use crate::model::Model;
use crate::ownership::{in_scope, may_publish, owner_of, symbol_port};

/// Each import between owned components and the grant that covers it, in reply order.
///
/// Without the symbol feature a profile does not judge an import whose target has a `through`
/// entry with a symbol (`dependency_symbols` is false): the import is left out, and the profile
/// limit of the scope proof (`limits.rs`) names such an entry. Without a statement of the
/// collector it holds the whole run; with a stated `Unsupported` it holds each `complete_requires`
/// rule (AD-500).
pub fn crossings<'m>(model: &'m Model, rule: &CompleteRequires) -> Vec<Crossing<'m>> {
    if let Some(doors) = model.graph().written_doors() {
        return doors.crossings(model, crate::written_doors::Policy::Requires);
    }
    if model.graph().observed().analysis.written_sites_required {
        return Vec::new();
    }
    let components = model.components();
    let all = model.graph().imports().iter().filter(|i| i.reexport);
    let reexports: Vec<_> = all
        .map(|i| (i.source_module(), i.target_module()))
        .collect();
    // `dependency_symbols`: a profile judges symbol ports only with the symbol feature
    // (`check/evaluation/evaluate.py:1061`).
    let observed = model.graph().observed();
    let symbols = observed.symbol_feature
        || observed
            .profile_limits
            .is_some_and(|limits| limits.dependency_symbols == LimitSupport::Supported);
    let mut owners: HashMap<&str, Option<ComponentId>> = HashMap::new();
    let mut owner = |module: &'m str| {
        *owners
            .entry(module)
            .or_insert_with(|| owner_of(components, module))
    };
    let mut found = Vec::new();
    // A mount judges only the imports of its domain (`source_modules`, AD-385).
    let imports = model.graph().imports().iter();
    for import in imports.filter(|import| model.selects(import.source_module())) {
        let (Some(from), Some(to)) = (owner(import.source_module()), owner(import.target_module()))
        else {
            continue;
        };
        if from == to || (import.under_type_checking() && !rule.include_type_checking()) {
            continue;
        }
        let (Some(source), Some(target)) = (components.get(from), components.get(to)) else {
            continue;
        };
        if !symbols && symbol_port(source, target) {
            continue;
        }
        let named = import.symbols_known()
            && (!import.under_type_checking() || import.symbol().is_none())
            && import.symbol() != Some("*");
        let (module, symbol) = (import.target_module(), import.symbol());
        let mut permission = grant_covers(source, target, module, symbol, named);
        let assess = |publisher, module, symbol| {
            components.get(publisher).and_then(|publisher| {
                grant_covers(source, publisher, module, Some(symbol), symbols)
            })
        };
        if permission != Some(true) && import.selected_impl() {
            if let Some(port) = operand_port(import, &mut owner, (from, to), assess) {
                permission = port;
            } else if permission == Some(false)
                && may_publish(source, target, module, (components, &reexports))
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

/// The first crossing is the actual port. The last hop must belong to the owner of the impl.
/// A located port can still lack the symbol evidence for a grant.
fn operand_port<'a>(
    import: &'a Import,
    owner: &mut impl FnMut(&'a str) -> Option<ComponentId>,
    (source, implementation): (ComponentId, ComponentId),
    grant: impl FnOnce(ComponentId, &'a str, &'a str) -> Option<bool>,
) -> Option<Option<bool>> {
    if !import.route_complete() {
        return None;
    }
    let chain = import.reexport_chain();
    let (definition, _) = chain.last()?.rsplit_once('.')?;
    if owner(definition)? != implementation {
        return Some(Some(false));
    }
    for hop in chain {
        let (module, symbol) = hop.rsplit_once('.')?;
        let publisher = owner(module)?;
        if publisher != source {
            return Some(grant(publisher, module, symbol));
        }
    }
    None
}

/// Whether a requirement covers a known import or a possible edge without a proven symbol.
pub(crate) fn grant_covers(
    source: &Component,
    target: &Component,
    module: &str,
    symbol: Option<&str>,
    named: bool,
) -> Option<bool> {
    let entries = || {
        source
            .requires()
            .iter()
            .flatten()
            .filter(|entry| entry.component() == target.label())
    };
    let covered = entries().any(|entry| {
        entry.through().is_empty()
            || entry.through().iter().any(|port| {
                port_matches(
                    port.as_text(),
                    module,
                    if named { symbol } else { None },
                    true,
                ) == Some(true)
            })
    });
    if covered {
        return Some(true);
    }
    let undecided = !named
        && entries().any(|entry| {
            entry
                .through()
                .iter()
                .any(|port| port_matches(port.as_text(), module, symbol, false).is_none())
        });
    (!undecided).then_some(false)
}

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
