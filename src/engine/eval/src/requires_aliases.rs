// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Proven re-export alias index over `Model` imports for `complete_requires` and `grant.uses`.

use std::collections::{HashMap, HashSet};

use archkeel_model::{Import, Model, SignatureRelation};

use crate::crossing::Crossing;

/// Maps between re-export facades (`pkg.api.Symbol`) and their defining targets
/// (`pkg.impl.Symbol`), while tracking ambiguous or incomplete routes.
#[derive(Debug, Default)]
pub(crate) struct ReexportAliases {
    resolved: HashMap<String, String>,
    ambiguous: HashSet<String>,
    ambiguous_modules: HashSet<String>,
}

impl ReexportAliases {
    pub(crate) fn of(model: &Model) -> Self {
        let mut candidates: HashMap<String, HashSet<String>> = HashMap::new();
        let mut ambiguous = HashSet::new();
        let mut ambiguous_modules = HashSet::new();

        for import in model.graph().imports() {
            let symbol = import.symbol();
            let incomplete =
                !import.symbols_known() || !import.route_complete() || symbol == Some("*");
            if incomplete {
                record_incomplete(import, symbol, &mut ambiguous, &mut ambiguous_modules);
            } else {
                record_complete(import, symbol, &mut candidates);
            }
        }

        let mut resolved = HashMap::new();
        for (facade, endpoints) in candidates {
            if endpoints.len() > 1 || ambiguous.contains(&facade) {
                ambiguous.insert(facade);
            } else if let Some(endpoint) = endpoints.into_iter().next() {
                resolved.insert(facade, endpoint);
            }
        }

        Self {
            resolved,
            ambiguous,
            ambiguous_modules,
        }
    }

    pub(crate) fn is_ambiguous(&self, qualified: &str) -> bool {
        if self.ambiguous.contains(qualified) {
            return true;
        }
        qualified
            .rsplit_once('.')
            .is_some_and(|(module, _)| self.ambiguous_modules.contains(module))
    }

    /// `Some(true)` when proven equivalent, `Some(false)` when distinct, `None` when ambiguous.
    pub(crate) fn equivalent(&self, a: &str, b: &str) -> Option<bool> {
        if a == b {
            return Some(true);
        }
        if self.is_ambiguous(a) || self.is_ambiguous(b) {
            return None;
        }
        Some(self.canonical(a) == self.canonical(b))
    }

    pub(crate) fn any_equivalent(
        &self,
        candidates: impl IntoIterator<Item = impl AsRef<str>>,
        target: &str,
    ) -> Option<bool> {
        let mut ambiguous = false;
        for candidate in candidates {
            match self.equivalent(candidate.as_ref(), target) {
                Some(true) => return Some(true),
                None => ambiguous = true,
                Some(false) => {}
            }
        }
        (!ambiguous).then_some(false)
    }

    fn canonical<'a>(&'a self, mut name: &'a str) -> &'a str {
        for _ in 0..8 {
            let Some(next) = self.resolved.get(name) else {
                break;
            };
            name = next.as_str();
        }
        name
    }
}

fn record_incomplete(
    import: &Import,
    symbol: Option<&str>,
    ambiguous: &mut HashSet<String>,
    ambiguous_modules: &mut HashSet<String>,
) {
    if import.is_reexport() {
        let named = import.published_as().or(symbol).filter(|name| *name != "*");
        if let Some(name) = named {
            ambiguous.insert(format!("{}.{name}", import.source_module()));
        } else {
            ambiguous_modules.insert(import.source_module().to_owned());
        }
    }
    if let Some(sym) = symbol.filter(|sym| *sym != "*") {
        ambiguous.insert(format!("{}.{sym}", import.target_module()));
    }
}

fn record_complete(
    import: &Import,
    symbol: Option<&str>,
    candidates: &mut HashMap<String, HashSet<String>>,
) {
    let chain = import.reexport_chain();
    if let Some(endpoint) = (chain.len() >= 2).then(|| chain.last()).flatten() {
        for hop in chain.iter().filter(|hop| *hop != endpoint) {
            candidates
                .entry(hop.clone())
                .or_default()
                .insert(endpoint.clone());
        }
    }
    if !import.is_reexport() {
        return;
    }
    let Some(alias_name) = import.published_as().or(symbol) else {
        return;
    };
    let facade = format!("{}.{alias_name}", import.source_module());
    let endpoint = chain
        .last()
        .cloned()
        .or_else(|| symbol.map(|sym| format!("{}.{sym}", import.target_module())));
    if let Some(endpoint) = endpoint.filter(|ep| *ep != facade) {
        candidates.entry(facade).or_default().insert(endpoint);
    }
}

/// The unresolved operand that the collector kept for an imported alias.
pub(crate) fn alias_cause(model: &Model, c: &Crossing<'_>) -> Option<&'static str> {
    let binding = format!("{}:{}", c.import.target_module(), c.import.symbol()?);
    match model.related_declaration(Some(&binding)) {
        SignatureRelation::Matched(entity) => entity.alias_gap.map(|gap| gap.as_str()),
        // Without the table the caller states its own UNKNOWN reason for the route.
        SignatureRelation::NoSymbolTable(_)
        | SignatureRelation::BindingMissing
        | SignatureRelation::UnprovenBinding { .. }
        | SignatureRelation::NoObserved { .. }
        | SignatureRelation::Ambiguous(_)
        | SignatureRelation::ObservedIncomplete(_) => None,
    }
}
