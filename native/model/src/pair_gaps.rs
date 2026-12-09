// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Assign unresolved import pairs and measure their possible cycles (AD-384).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use archkeel_contract::Component;

use crate::condensation::component_members;
use crate::coverage::PairOrigin;
use crate::graph::Graph;
use crate::ids::{ComponentId, Table};
use crate::imports::{Import, Resolved};
use crate::observed::ObservedPairGap;
use crate::ownership::owner_of;

/// One pair gap and the facts of its two ends that a reading needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PairGap {
    /// The gap fact ID.
    pub id: String,
    /// The source module.
    pub source: String,
    /// The target module.
    pub target: String,
    /// Both ends are modules of the reply.
    pub observed: bool,
    /// The one owner of each end, or `None` for zero or many.
    pub owners: [Option<ComponentId>; 2],
    /// The target module imports an external package: it can re-export it.
    pub target_external: bool,
    /// The gap is about internal dispatch only.
    pub dispatch: bool,
    /// The gap leaves only the effects of executing an impl unknown.
    pub execution: bool,
    /// The gap does not hide a written source name.
    pub no_name_route: bool,
    /// Observed members of the possible module cycle through this pair, if one exists.
    pub module_cycle: Option<Arc<[String]>>,
    /// Members of the possible component cycle through this pair, if one exists.
    pub component_cycle: Option<Arc<[ComponentId]>>,
}

impl PairGap {
    /// The observed kind of this unresolved pair.
    pub fn origin(&self) -> PairOrigin {
        origin(self.observed, self.execution, self.dispatch)
    }
}

fn endpoints<'g>(
    gaps: &'g [ObservedPairGap],
    imports: &'g [Import],
    modules: &'g HashSet<&'g str>,
    module_packages: &'g HashMap<&'g str, &'g str>,
    is_rust_facade: bool,
) -> impl Iterator<Item = (&'g str, &'g str)> {
    imports
        .iter()
        .filter_map(move |import| {
            let target = crate::edges::semantic_target(
                import,
                |name| modules.contains(name),
                is_rust_facade,
                |a, b| {
                    module_packages
                        .get(a)
                        .zip(module_packages.get(b))
                        .is_some_and(|(pa, pb)| pa == pb)
                },
            )?;
            Some((import.source_module(), target))
        })
        .chain(
            gaps.iter()
                .map(|gap| (gap.source.as_str(), gap.target.as_str())),
        )
}

/// The module graph is shared by all models of the reply, including the mounted parts.
pub(crate) fn measure_module_cycles(
    gaps: &mut [ObservedPairGap],
    modules: &HashSet<&str>,
    files: &[archkeel_facts::envelope::FileFact],
    imports: &[Import],
    is_rust_facade: bool,
) {
    if gaps.is_empty() {
        return;
    }
    let module_packages: HashMap<&str, &str> = files
        .iter()
        .map(|file| (file.module.as_str(), file.package.as_str()))
        .collect();
    let edges = endpoints(gaps, imports, modules, &module_packages, is_rust_facade).collect();
    let cycles = cycles(&edges, |name| {
        modules.contains(name).then(|| name.to_owned())
    });
    let members: Vec<_> = gaps
        .iter()
        .map(|gap| shared_cycle(&cycles, gap.source.as_str(), gap.target.as_str()))
        .collect();
    for (gap, cycle) in gaps.iter_mut().zip(members) {
        gap.module_cycle = cycle;
    }
}

/// The assigned pair observations and their possible return paths.
pub(crate) fn pairs(components: &Table<ComponentId, Component>, graph: &Graph) -> Vec<PairGap> {
    let gaps = &graph.observed().pair_gaps;
    if gaps.is_empty() {
        return Vec::new();
    }
    let modules: HashSet<&str> = graph.modules().iter().map(|(_, m)| m.name()).collect();
    let external: HashSet<&str> = graph
        .imports()
        .iter()
        .filter(|import| matches!(import.resolved, Resolved::External(_)))
        .map(|import| import.source_module())
        .collect();
    let mut owners = BTreeMap::new();
    let mut owner = |name| {
        *owners
            .entry(name)
            .or_insert_with(|| owner_of(components, name))
    };
    let empty_packages: HashMap<&str, &str> = HashMap::new();
    let component_edges = endpoints(gaps, graph.imports(), &modules, &empty_packages, false)
        .filter_map(|(from, to)| Some((owner(from)?, owner(to)?)))
        .filter(|(from, to)| from != to)
        .collect();
    let component_cycles = cycles(&component_edges, Some);
    let mut found = Vec::new();
    for ObservedPairGap {
        source,
        target,
        dispatch,
        execution,
        no_name_route,
        id,
        module_cycle,
    } in gaps
    {
        let owners = [owner(source), owner(target)];
        let component_cycle = owners[0]
            .zip(owners[1])
            .filter(|(from, to)| from != to)
            .and_then(|(from, to)| shared_cycle(&component_cycles, from, to));
        let gap = PairGap {
            id: id.clone(),
            source: source.clone(),
            target: target.clone(),
            observed: modules.contains(source.as_str()) && modules.contains(target.as_str()),
            owners,
            target_external: external.contains(target.as_str()),
            dispatch: *dispatch,
            execution: *execution,
            no_name_route: *no_name_route,
            module_cycle: module_cycle.clone(),
            component_cycle,
        };
        found.push(gap);
    }
    found
}

fn cycles<N: Copy + Ord, M>(
    edges: &BTreeSet<(N, N)>,
    member: impl Fn(N) -> Option<M>,
) -> BTreeMap<N, Arc<[M]>> {
    let nodes: Vec<_> = edges
        .iter()
        .flat_map(|&(from, to)| [from, to])
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let links: Vec<_> = edges
        .iter()
        .filter_map(|(from, to)| {
            Some((
                nodes.binary_search(from).ok()?,
                nodes.binary_search(to).ok()?,
            ))
        })
        .collect();
    let mut found = BTreeMap::new();
    for group in component_members(nodes.len(), &links) {
        if let [only] = group.as_slice() {
            let node = nodes[*only];
            if !edges.contains(&(node, node)) {
                continue;
            }
        }
        let members: Arc<[_]> = group
            .iter()
            .filter_map(|&node| member(nodes[node]))
            .collect();
        found.extend(
            group
                .into_iter()
                .map(|node| (nodes[node], Arc::clone(&members))),
        );
    }
    found
}

fn shared_cycle<N: Ord, M>(cycles: &BTreeMap<N, Arc<[M]>>, from: N, to: N) -> Option<Arc<[M]>> {
    let cycle = cycles.get(&from)?;
    Arc::ptr_eq(cycle, cycles.get(&to)?).then(|| Arc::clone(cycle))
}

#[cfg(test)]
#[test]
fn cycle_candidates_follow_a_deep_chain_without_recursion() {
    let last = 99_999;
    let mut chain: BTreeSet<_> = (0..last).map(|node| (node, node + 1)).collect();
    assert!(cycles(&chain, Some).is_empty());
    chain.insert((last, 0));
    assert_eq!(
        shared_cycle(&cycles(&chain, Some), last, 0).unwrap().len(),
        last + 1
    );
}

/// Why a gap holds an interface rule (`Reads::Interface`), from its flags.
pub(crate) fn origin(observed: bool, execution: bool, dispatch: bool) -> PairOrigin {
    match (observed, execution, dispatch) {
        (false, _, _) => PairOrigin::UnobservedModule,
        (true, false, true) => PairOrigin::Dispatch,
        (true, false, false) => PairOrigin::NotExecutionOnly,
        (true, true, _) => PairOrigin::UnownedEnd,
    }
}
