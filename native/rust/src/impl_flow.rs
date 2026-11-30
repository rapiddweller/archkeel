// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The value flow of a method call into the file of a type (#1571).
//!
//! A call `x.m()` whose receiver no proof resolves may reach a member `m` in the file of its type
//! `S` in `c`. The caller can hold a value of `S` only through a chain of dependencies to code that
//! names `S`, and that code has an edge into `c` (or is `c`). Each gap that this adds is a new step
//! of the graph, so the check runs until no candidate changes.

use std::collections::{BTreeSet, HashMap, HashSet};

use archkeel_facts::vocab::ResolutionDimension;

use crate::builder::Builder;
use crate::crates::Workspace;
use crate::definitions::MethodCall;
pub(super) use crate::impl_globs::Foreign;
use crate::impl_globs::{dispatch_gap, names_type, visible};
use crate::modules::Index;
use crate::site::Site;
use crate::tree::Module;
use crate::type_reach_filter::Filter;

pub(super) use super::orphans::{Anchors, LazyHome, LazyHomes};

#[path = "impl_flow_graph.rs"]
mod graph;
use graph::{build_ancestors, build_ingress, import_edges, BitSet, Graph, Reach, EMPTY_REACH};

/// Compact pending candidate waiting for value-flow settlement (#1942).
pub(super) struct Pending {
    pub(super) source: u32,
    pub(super) site: u32,
    pub(super) target: u32,
    pub(super) reason: u32,
    pub(super) erased: bool,
    pub(super) execution: bool,
    pub(super) no_name_route: bool,
    /// The other site of the pair, with the cited site in `site` (AD-1550).
    pub(super) home: Option<u32>,
}

/// Interned candidate pool sharing `Builder`'s string table (#1942).
pub(super) struct PendingPool {
    pub(super) sites: Vec<(u32, Site)>,
    site_index: HashMap<(u32, i64, i64, i64), u32>,
    macro_sites: HashMap<u32, (i64, i64)>,
    pub(super) items: Vec<Pending>,
}

impl PendingPool {
    pub(super) fn new() -> Self {
        Self {
            sites: Vec::new(),
            site_index: HashMap::new(),
            macro_sites: HashMap::new(),
            items: Vec::new(),
        }
    }

    fn intern_site(&mut self, builder: &mut Builder, rel: &str, site: &Site) -> u32 {
        let rel_id = builder.intern_text(rel);
        let key = (rel_id, site.line, site.end_line, site.column);
        if let Some(&id) = self.site_index.get(&key) {
            return id;
        }
        let id = u32::try_from(Vec::len(&self.sites)).unwrap_or(u32::MAX);
        self.sites.push((rel_id, site.clone()));
        self.site_index.insert(key, id);
        id
    }

    pub(super) fn push(
        &mut self,
        builder: &mut Builder,
        (source, target): (&str, &str),
        (rel, site, macro_site): (&str, &Site, Option<(i64, i64)>),
        reason: &str,
        (erased, execution, no_name_route): (bool, bool, bool),
        home: Option<(&str, &Site)>,
    ) {
        let home = home.map(|(rel, site)| self.intern_site(builder, rel, site));
        let site = self.intern_site(builder, rel, site);
        if let Some(invocation) = macro_site {
            self.macro_sites.insert(site, invocation);
        }
        self.items.push(Pending {
            source: builder.intern_text(source),
            site,
            target: builder.intern_text(target),
            reason: builder.intern_text(reason),
            erased,
            execution,
            no_name_route,
            home,
        });
    }

    /// The compiler resolved the written call of a named candidate to another module (AD-1185): the named doubt
    /// is settled. `Some(runs)` says whether an argument of the call can still run code of the target (AD-1550).
    pub(super) fn elsewhere(
        &self,
        (builder, index): (&Builder, &Index<'_>),
        reach: Option<&Filter<'_>>,
        pending: &Pending,
    ) -> Option<bool> {
        if pending.execution {
            return None;
        }
        let (rel, site) = self.site_of(pending.site)?;
        let target = index.rel(builder.interned_text(pending.target))?;
        let at = (builder.interned_text(rel), site.line, site.column);
        Filter::resolved_elsewhere(
            reach,
            target,
            at,
            self.macro_sites.get(&pending.site).copied(),
        )
    }

    pub(super) fn site_of(&self, id: u32) -> Option<(u32, &Site)> {
        let (rel, site) = self.sites.get(usize::try_from(id).ok()?)?;
        Some((*rel, site))
    }
}

struct CallerEntry {
    id: u32,
    crate_index: usize,
}

struct FlowContext<'a> {
    index: &'a Index<'a>,
    edges: HashSet<(u32, u32)>,
    ancestors: Vec<Vec<u32>>,
    callers: Vec<CallerEntry>,
    crate_deps: &'a [Vec<bool>],
    named: HashSet<(u32, u32)>,
    ingress: BitSet,
    pool: &'a PendingPool,
    /// The compiler type-reach filter (AD-1047), when the scan has facts.
    reach: Option<&'a Filter<'a>>,
}

/// Keep known origins first. An erased value can also come from shared storage or unread code.
pub(super) fn settle(
    builder: &mut Builder,
    mut pool: PendingPool,
    (index, modules): (&Index<'_>, &[Module]),
    homes: &LazyHomes,
) {
    let callers: Vec<CallerEntry> = modules
        .iter()
        .map(|module| CallerEntry {
            id: builder.intern_text(&module.module),
            crate_index: module.crate_index,
        })
        .collect();
    let facts = std::mem::take(&mut builder.type_reach);
    let ordinary = index.ordinary_modules(modules);
    let binary_owner =
        |root: &str, path: &str, file: Option<&str>| index.binary_owner(root, path, file);
    let filter = (!facts.is_empty())
        .then(|| Filter::new(&facts, &ordinary, builder.exclude_tests, binary_owner));
    if filter.as_ref().is_some_and(|f| Filter::matched(f) == 0) {
        builder.gap(Filter::no_module(), None, "");
    }
    builder.reach_used = filter.as_ref().is_some_and(|f| Filter::matched(f) > 0);
    let edges = import_edges(builder);
    let methods = builder.selected_edges(index, modules, filter.as_ref());
    let mut open = std::mem::take(&mut pool.items);
    // A named doubt that the compiler settles can leave an execution doubt (AD-1550).
    open.retain_mut(|p| {
        if !p.execution
            && pool.site_of(p.site).is_some_and(|(file, at)| {
                methods.contains(&(p.source, p.target, file, at.line, at.column))
            })
        {
            return false;
        }
        match pool.elsewhere((builder, index), filter.as_ref(), p) {
            None => true,
            Some(false) => false,
            Some(true) => {
                if let Some(home) = p.home {
                    p.home = Some(p.site);
                    (p.site, p.execution) = (home, true);
                }
                true
            }
        }
    });
    let mut ctx = FlowContext {
        index,
        edges,
        ancestors: build_ancestors(builder),
        callers,
        crate_deps: &homes.crate_deps,
        named: named_pairs(&open),
        ingress: BitSet::new(builder.interned_count()),
        pool: &pool,
        reach: filter.as_ref(),
    };
    seed_impls(builder, &ctx, &homes.trait_homes);
    open = settle_pending(builder, open, &ctx, &homes.trait_homes, false);
    if homes.drop_homes.is_empty() {
        return;
    }
    let ingress = build_ingress(builder, index, modules);
    if !ingress.has_bits() {
        return;
    }
    ctx.ancestors = build_ancestors(builder);
    ctx.named = named_pairs(&open);
    ctx.ingress = ingress;
    drop(settle_pending(builder, open, &ctx, &homes.drop_homes, true));
}

fn named_pairs(open: &[Pending]) -> HashSet<(u32, u32)> {
    open.iter()
        .filter(|pending| !pending.execution)
        .map(|pending| (pending.source, pending.target))
        .collect()
}

fn seed_impls(builder: &mut Builder, ctx: &FlowContext<'_>, homes: &[LazyHome]) {
    let has_facts = builder.reach_used;
    for home in homes
        .iter()
        .filter(|home| home.anchors.needs_seed(has_facts))
    {
        for caller in &ctx.callers {
            if !crate_reaches(ctx.crate_deps, caller.crate_index, home.crate_index) {
                continue;
            }
            let source = builder.interned_text(caller.id).to_owned();
            let target = builder.interned_text(home.target).to_owned();
            dispatch_gap(
                builder,
                &ctx.edges,
                (&source, &target),
                ((&home.rel, &home.site), None),
                &home.reason,
                (ctx.reach.map(|_| ResolutionDimension::Imports), false, true),
                (ctx.index, ctx.reach),
            );
        }
    }
}

fn settle_pending(
    builder: &mut Builder,
    mut open: Vec<Pending>,
    ctx: &FlowContext<'_>,
    homes: &[LazyHome],
    erased_homes: bool,
) -> Vec<Pending> {
    let size = builder.interned_count();
    loop {
        let graph = Graph::of(builder, &ctx.edges, size);
        let mut reach: Vec<Option<Reach>> = (0..size).map(|_| None).collect();
        let (ready, waiting): (Vec<_>, Vec<_>) = open.into_iter().partition(|pending| {
            let found = reach_of(&mut reach, pending.source, &graph, ctx);
            if pending.erased {
                found.any || found.ingress
            } else {
                found.any || found.targets.has_bit(pending.target)
            }
        });
        for pending in &ready {
            emit_pending(builder, pending, ctx);
        }
        let added = !homes.is_empty()
            && ctx.callers.iter().fold(false, |any, caller| {
                any | settle_caller_homes(
                    builder,
                    &mut reach,
                    &graph,
                    ctx,
                    caller,
                    homes,
                    erased_homes,
                )
            });
        if ready.is_empty() && !added {
            return waiting;
        }
        open = waiting;
    }
}

fn reach_of<'r>(
    cache: &'r mut [Option<Reach>],
    source: u32,
    graph: &Graph,
    ctx: &FlowContext<'_>,
) -> &'r Reach {
    let slot = usize::try_from(source).unwrap_or(0);
    if let Some(cell) = cache.get_mut(slot) {
        return cell.get_or_insert_with(|| graph.reach(source, &ctx.ancestors, &ctx.ingress));
    }
    &EMPTY_REACH
}

fn emit_pending(builder: &mut Builder, pending: &Pending, ctx: &FlowContext<'_>) {
    let Some((rel_id, site)) = ctx.pool.site_of(pending.site) else {
        return;
    };
    let rel = builder.interned_text(rel_id).to_owned();
    let reason = builder.interned_text(pending.reason).to_owned();
    let source = builder.interned_text(pending.source).to_owned();
    let target = builder.interned_text(pending.target).to_owned();
    if !pending.execution
        && pending.source != pending.target
        && ctx.edges.contains(&(pending.source, pending.target))
    {
        builder.named_site(
            (&source, &target),
            (&rel, site),
            &reason,
            pending.no_name_route,
        );
        return;
    }
    let dimension = if pending.execution && !ctx.named.contains(&(pending.source, pending.target)) {
        ResolutionDimension::RuntimeEffects
    } else {
        ResolutionDimension::Imports
    };
    dispatch_gap(
        builder,
        &ctx.edges,
        (&source, &target),
        (
            (&rel, site),
            pending.home.and_then(|id| ctx.pool.site_of(id)),
        ),
        &reason,
        (Some(dimension), pending.no_name_route, pending.execution),
        (ctx.index, ctx.reach),
    );
}

fn settle_caller_homes(
    builder: &mut Builder,
    reach: &mut [Option<Reach>],
    graph: &Graph,
    ctx: &FlowContext<'_>,
    caller: &CallerEntry,
    homes: &[LazyHome],
    erased: bool,
) -> bool {
    let mut added = false;
    for home in homes {
        let pair = (caller.id, home.target);
        if caller.id == home.target
            || ctx.edges.contains(&pair)
            || builder.gapped.contains_key(&pair)
            || home.anchors.needs_seed(builder.reach_used)
        {
            continue;
        }
        if !erased && !crate_reaches(ctx.crate_deps, caller.crate_index, home.crate_index) {
            continue;
        }
        let found = reach_of(reach, caller.id, graph, ctx);
        let ready = if erased {
            found.any || found.ingress
        } else {
            found.any
                || match &home.anchors {
                    Anchors::Here => found.targets.has_bit(home.target),
                    Anchors::Elsewhere(origins) => origins
                        .iter()
                        .flatten()
                        .any(|&anchor| anchor == caller.id || found.targets.has_bit(anchor)),
                    Anchors::Unresolved => false,
                }
        };
        let (source, target) = (
            builder.interned_text(caller.id),
            builder.interned_text(home.target),
        );
        if !ready {
            continue;
        }
        let (source, target) = (source.to_owned(), target.to_owned());
        let dimension = if ctx.named.contains(&pair) {
            ResolutionDimension::Imports
        } else {
            ResolutionDimension::RuntimeEffects
        };
        added |= dispatch_gap(
            builder,
            &ctx.edges,
            (&source, &target),
            ((&home.rel, &home.site), None),
            &home.reason,
            (Some(dimension), true, true),
            (ctx.index, ctx.reach),
        );
    }
    added
}

/// Record pending gaps of an unresolved call directly into the compact candidate pool (#1942).
pub(super) fn push_own_candidates(
    builder: &mut Builder,
    pool: &mut PendingPool,
    workspace: &Workspace,
    (module, at): (&Module, &str),
    call: &MethodCall,
    (owned, aliases): (&[Foreign<'_>], &BTreeSet<&str>),
    (keep, no_name_route): (Keep<'_>, bool),
) {
    for block in owned
        .iter()
        .filter(|block| keep(block))
        .filter(|block| names_type(module, call, &block.ty, aliases))
        .filter(|block| visible(workspace, (module, at), call, block))
    {
        let target = block.module.module.as_str();
        let reason = format!(
            "A method call may reach the method {} of a type in its own file {target}",
            call.name
        );
        pool.push(
            builder,
            (&module.module, target),
            (&module.rel, &call.site, call.macro_site),
            &reason,
            (false, false, no_name_route),
            Some((&block.module.rel, block.site)),
        );
    }
}

/// Whether the type of a receiver lets a call reach the members of a block of this type (#1571).
pub(super) type Keep<'k> = &'k dyn Fn(&Foreign<'_>) -> bool;

fn crate_reaches(deps: &[Vec<bool>], from: usize, to: usize) -> bool {
    from == to || deps.get(from).and_then(|row| row.get(to)).copied() == Some(true)
}

#[cfg(test)]
#[path = "impl_flow_tests.rs"]
mod tests;
