// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! What each import record names (AD-604, AD-608): the item, the type of a member, a glob or a
//! whole module, the publication route of the item, and the name that a re-export publishes
//! outside its crate. `module_edges.rs` and `edges.rs` write the records; this file names them.

use archkeel_facts::vocab::RouteWithheld;
use archkeel_facts::{ImportFact, Record};

use crate::modules::{Edge, Index};
use crate::routes::{route, Publications, Route, RouteEnd};
use crate::scan::{Reference, Via};

/// What an import names (AD-604): the item, the type of a member, a glob (`*`) or a whole module
/// (`None`), with the publication route of the item.
pub(crate) struct ImportName {
    symbol: Option<String>,
    route: Route,
}

impl ImportName {
    /// A whole module or crate: no name of it, and no route.
    pub(crate) fn whole() -> Self {
        ImportName {
            symbol: None,
            route: Route::none(),
        }
    }

    /// A glob names every name of its module, and the scan does not know which one a use takes.
    pub(crate) fn glob() -> Self {
        ImportName {
            symbol: Some("*".to_owned()),
            route: Route::none(),
        }
    }

    /// The first unread package in a proven publication route, not the item's origin.
    pub(crate) fn external_package(&self) -> Option<&str> {
        self.route.external_package.as_deref()
    }
}

pub(crate) fn named(
    index: &Index<'_>,
    roots: &mut Publications,
    edge: &Edge,
    via: &Via,
) -> ImportName {
    if matches!(via, Via::Glob { .. }) {
        return glob_of(item(index, &edge.lexical, edge.symbol.as_deref()));
    }
    if let Some((at, ty)) = &edge.member_of {
        if let Some(route) = roots.member(index, &edge.module, &edge.lexical, at, ty) {
            return ImportName {
                symbol: Some(ty.clone()),
                route,
            };
        }
        // A symbol on this edge also counts as a use of that name in the impl module.
        return ImportName {
            symbol: None,
            route: Route::walked(Vec::new(), false, &edge.lexical, ty),
        };
    }
    item(index, &edge.lexical, edge.symbol.as_deref())
}

/// What a glob names (AD-668): a glob of an item (`use E::*`, the variants of an enum) names that
/// item, as the path names it; a glob of a module takes names that the scan does not list (`*`).
pub(crate) fn glob_of(name: ImportName) -> ImportName {
    if name.symbol.is_some() {
        name
    } else {
        ImportName::glob()
    }
}

/// The item that a path names after the module `lexical`, and its route; `None` for a module.
pub(crate) fn item(index: &Index<'_>, lexical: &str, symbol: Option<&str>) -> ImportName {
    match symbol.filter(|name| !name.is_empty()) {
        Some(name) => ImportName {
            symbol: Some(name.to_owned()),
            route: route(index, lexical, name),
        },
        None => ImportName {
            symbol: None,
            route: Route::none(),
        },
    }
}

/// The name that a `use` leaf publishes outside its crate (AD-608): a `pub use` at module level of
/// the root of a library crate. A glob publishes names that the scan does not list (`*`). A leaf
/// with a restricted visibility (`pub(crate)`) publishes nothing outside the crate.
pub(crate) fn published(index: &Index<'_>, module: &str, reference: &Reference) -> Option<String> {
    let frame = index.frame(module)?;
    let krate = frame.krate();
    let root = krate
        .primary
        .as_ref()
        .is_some_and(|root| root.module == module);
    if !(krate.library && root) || frame.lexical_at(&reference.scope) != module {
        return None;
    }
    match &reference.via {
        Via::Use {
            binding: Some(name),
            reexport: true,
            block: false,
        } if name != "_" && !frame.module.scan.restricted_bindings.contains(name) => {
            Some(name.clone())
        }
        Via::Glob {
            reexport: true,
            block: false,
        } => Some("*".to_owned()),
        _ => None,
    }
}

/// The record with the name that it imports: the collector reads the name of each import.
pub(crate) fn with_name(mut record: Record<ImportFact>, named: ImportName) -> Record<ImportFact> {
    let data = record.data.data_mut();
    data.symbol = named.symbol;
    data.symbols_known = data.symbol.is_some() || matches!(named.route.end, RouteEnd::NoItem);
    let Route { hops, end, .. } = named.route;
    data.route_complete = match end {
        RouteEnd::NoItem => None,
        RouteEnd::ReachedEnd => Some(true),
        RouteEnd::BlockedAt(at) => {
            data.route_withheld = Some(RouteWithheld::UncertainHop);
            data.route_withheld_at = Some(at);
            Some(false)
        }
    };
    data.reexport_chain = (!hops.is_empty()).then_some(hops);
    record
}
