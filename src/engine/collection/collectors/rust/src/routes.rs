// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The publication route of a name (AD-604): each module that publishes the name on the way from
//! the module that a path names to the module that defines it, as `module.name` hops.
//!
//! Each hop is true: the path, or the `use` leaf of the hop before it, names that name in that
//! module, and rustc resolved it. The route is complete only when each step is certain, by the
//! rules of AD-544 (`cross_outcome`): no attribute can swap the file of the module, the file
//! declares the name once (in any namespace, at any depth), no macro call in item place can add a
//! declaration, and the name is a definition of the module or the one module-level `use` leaf
//! that binds it. A definition ends the route, and so does a
//! leaf into a crate outside the workspace, which the scan does not read. At any other step (a
//! glob or a macro may give the name, a leaf that names a module, the step limit) the route stops
//! and is not complete: a later hop may follow. An item of an inline module has no hop, because
//! a hop names a file module.

use crate::definitions::Owner;
use crate::modules::{Frame, Index, Outcome, MAX_HOPS};
use crate::resolve::{classify, Found, Named};
use crate::scan::{Reference, Via};

/// The hops of a route and where the walk stopped.
pub(crate) struct Route {
    pub hops: Vec<String>,
    pub end: RouteEnd,
    /// This package can publish an item that a different package defines.
    pub external_package: Option<String>,
}

pub(crate) enum RouteEnd {
    NoItem,
    ReachedEnd,
    BlockedAt(String),
}

impl Route {
    /// No route: the import names no single item.
    pub(crate) fn none() -> Self {
        Route {
            hops: Vec::new(),
            end: RouteEnd::NoItem,
            external_package: None,
        }
    }

    pub(crate) fn walked(hops: Vec<String>, complete: bool, at: &str, name: &str) -> Self {
        let end = if complete {
            RouteEnd::ReachedEnd
        } else {
            RouteEnd::BlockedAt(format!("{at}.{name}"))
        };
        Self {
            hops,
            end,
            external_package: None,
        }
    }
}

/// Where a `use` leaf takes a name.
enum Next {
    /// A name of a module of the workspace: its lexical module and the name there.
    Item(String, String),
    /// The sysroot, which does not give an external dependency.
    Sysroot,
    /// A package that the scan does not read.
    External { package: String, registry: bool },
}

/// The route of `name` in the lexical module `at`.
pub(crate) fn route(index: &Index<'_>, at: &str, name: &str) -> Route {
    let mut hops = Vec::new();
    let (mut at, mut name) = (at.to_owned(), name.to_owned());
    loop {
        let stop = |hops, complete| Route::walked(hops, complete, &at, &name);
        let Some(frame) = index.file_of(&at).and_then(|file| index.frame(file)) else {
            return stop(hops, false);
        };
        if frame.module.module != at || hops.len() > MAX_HOPS {
            return stop(hops, false);
        }
        hops.push(format!("{at}.{name}"));
        let scan = &frame.module.scan;
        let opaque = frame.module.gated && frame.module.gates.is_none();
        if !opaque && defined_here(frame, &name) {
            return stop(hops, true);
        }
        if opaque {
            return stop(hops, false);
        }
        if scan.counts.get(&name) != Some(&1) {
            return stop(hops, false);
        }
        let defined = scan.definitions.iter().find(|d| {
            d.name == name && d.owner == Owner::Module && frame.lexical_at(&d.scope) == at
        });
        if defined.is_some() {
            return stop(hops, true);
        }
        let [leaf] = frame.bound(&name) else {
            return stop(hops, false);
        };
        if !matches!(leaf.via, Via::Use { block: false, .. }) || frame.lexical_at(&leaf.scope) != at
        {
            return stop(hops, false);
        }
        match next(index, frame, leaf) {
            Some(Next::Item(module, item)) => (at, name) = (module, item),
            Some(Next::Sysroot) => return stop(hops, true),
            Some(Next::External { package, registry }) => {
                return Route {
                    external_package: Some(package),
                    ..stop(hops, registry)
                }
            }
            None => return stop(hops, false),
        }
    }
}

/// Whether the file declares the name and no written import can bind it, so the route ends there
/// (AD-608, AD-614). A name that a macro gives is not declared: its route stays open.
fn defined_here(frame: &Frame<'_>, name: &str) -> bool {
    let scan = &frame.module.scan;
    scan.counts.contains_key(name)
        && frame.bound(name).is_empty()
        && frame.globs().next().is_none()
        && scan.extern_crates.is_empty()
        && scan.self_aliases.is_empty()
}

/// The module and the name that a `use` leaf of `frame` names, by the rules of the edges: a
/// first segment that names a crate is that crate, any other path goes to the module resolver.
fn next(index: &Index<'_>, frame: &Frame<'_>, leaf: &Reference) -> Option<Next> {
    let first = leaf.names.first()?;
    let alias = index.is_alias(&frame.module.module, first);
    let found = classify(
        first,
        frame.krate(),
        &frame.module.scan.shadows,
        leaf.absolute,
    )
    .filter(|_| !alias);
    let outcome = match found {
        Some(Found::Edge(Named::Package { package, written })) => {
            let Some(root) = index.workspace().member_of(frame.krate(), &written).ok()? else {
                return Some(Next::External {
                    package,
                    registry: false,
                });
            };
            index.reach(&root.module, leaf.names.get(1..)?)
        }
        Some(Found::Edge(Named::Registry(package))) => {
            return Some(Next::External {
                package,
                registry: true,
            });
        }
        Some(Found::Edge(Named::Sysroot(_))) => return Some(Next::Sysroot),
        Some(Found::Shadowed) => return None,
        None => index.resolve(frame, leaf),
    };
    match outcome {
        Outcome::Edge(edge) => {
            let item = edge.symbol.filter(|name| !name.is_empty())?;
            // The item must be the last segment: `use a::T::V` names a variant of `T`.
            (leaf.names.last() == Some(&item)).then_some(Next::Item(edge.lexical, item))
        }
        Outcome::Crate(Named::Sysroot(_)) => Some(Next::Sysroot),
        Outcome::Crate(Named::Package { package, .. }) => Some(Next::External {
            package,
            registry: false,
        }),
        Outcome::Crate(Named::Registry(package)) => Some(Next::External {
            package,
            registry: true,
        }),
        Outcome::None | Outcome::Unknown(_) => None,
    }
}
