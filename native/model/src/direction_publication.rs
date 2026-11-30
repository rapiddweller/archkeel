// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The requires judgement of each crossing and its published type route (AD-2080).

use std::collections::HashMap;

use archkeel_contract::{CompleteRequires, Component};
use archkeel_facts::envelope::LimitSupport;

use crate::ids::ComponentId;
use crate::imports::Import;
use crate::model::Model;
use crate::ownership::{in_scope, may_publish, owner_of, symbol_port};

/// The judgement of one import that a rule names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Judged {
    /// The rule rejects the import.
    Fail,
    /// The rule accepts the import.
    Pass,
    /// The reply does not prove which names the import uses: an undecided position.
    Undecided,
}

/// One import between two components that a `complete_requires` rule judges.
#[derive(Clone, Copy, Debug)]
pub struct Crossing<'m> {
    /// The import that crosses.
    pub import: &'m Import,
    /// The component of the importing module.
    pub source: &'m Component,
    /// The component of the imported module.
    pub target: &'m Component,
    /// How the rule judged the crossing.
    pub judged: Judged,
}

/// The judgement of each import between two owned components, in reply order.
///
/// Without the symbol feature a profile does not judge an import whose target has a `through`
/// entry with a symbol (`dependency_symbols` is false): the import is left out, and the profile
/// limit of the scope proof (`limits.rs`) names such an entry. Without a statement of the
/// collector it holds the whole run; with a stated `Unsupported` it holds each `complete_requires`
/// rule (AD-500).
pub fn crossings<'m>(model: &'m Model, rule: &CompleteRequires) -> Vec<Crossing<'m>> {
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
        let mut judged = assessment(source, target, module, symbol, named);
        let assess = |publisher, module, symbol| {
            components
                .get(publisher)
                .map_or(Judged::Undecided, |publisher| {
                    assessment(source, publisher, module, Some(symbol), symbols)
                })
        };
        if judged != Judged::Pass && import.selected_impl() {
            if let Some(port) = operand_port(import, &mut owner, (from, to), assess) {
                judged = port;
            } else if judged == Judged::Fail
                && may_publish(source, target, module, (components, &reexports))
            {
                judged = Judged::Undecided;
            }
        }
        found.push(Crossing {
            import,
            source,
            target,
            judged,
        });
    }
    found
}

/// The first crossing is the actual port. The last hop must belong to the owner of the impl.
fn operand_port<'a>(
    import: &'a Import,
    owner: &mut impl FnMut(&'a str) -> Option<ComponentId>,
    (source, implementation): (ComponentId, ComponentId),
    assess: impl FnOnce(ComponentId, &'a str, &'a str) -> Judged,
) -> Option<Judged> {
    if !import.route_complete() {
        return None;
    }
    let chain = import.reexport_chain();
    let (definition, _) = chain.last()?.rsplit_once('.')?;
    if owner(definition)? != implementation {
        return Some(Judged::Fail);
    }
    for hop in chain {
        let (module, symbol) = hop.rsplit_once('.')?;
        let publisher = owner(module)?;
        if publisher != source {
            return Some(assess(publisher, module, symbol));
        }
    }
    None
}

/// Assess a known import or a possible edge without a proven symbol.
pub(crate) fn assessment(
    source: &Component,
    target: &Component,
    module: &str,
    symbol: Option<&str>,
    named: bool,
) -> Judged {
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
                port_judged(
                    port.as_text(),
                    module,
                    if named { symbol } else { None },
                    true,
                ) == Judged::Pass
            })
    });
    if covered {
        return Judged::Pass;
    }
    let undecided = !named
        && entries().any(|entry| {
            entry
                .through()
                .iter()
                .any(|port| port_judged(port.as_text(), module, symbol, false) == Judged::Undecided)
        });
    if undecided {
        Judged::Undecided
    } else {
        Judged::Fail
    }
}

/// `_required_port_assessment`: a module prefix, or an exact `module:symbol` port.
pub(crate) fn port_judged(port: &str, module: &str, symbol: Option<&str>, known: bool) -> Judged {
    let Some((port_module, port_symbol)) = port.split_once(':') else {
        return if in_scope(module, port) {
            Judged::Pass
        } else {
            Judged::Fail
        };
    };
    if module != port_module {
        Judged::Fail
    } else if !known {
        Judged::Undecided
    } else if symbol == Some(port_symbol) {
        Judged::Pass
    } else {
        Judged::Fail
    }
}

/// True when a selected impl is undecided: a port of its component can publish the type (AD-1136, #2069).
pub(crate) fn published_impl(found: &[Crossing<'_>]) -> bool {
    let selected = |c: &Crossing<'_>| c.judged == Judged::Undecided && c.import.selected_impl();
    found.iter().any(selected)
}
