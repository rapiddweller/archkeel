// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Measure possible return-path cycles for unresolved import pairs on the reply graph (AD-384).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use crate::condensation::component_members;
use crate::ids::{ModuleId, PackageId, Table};
use crate::imports::Import;
use crate::modules::{Module, Package};
use crate::observed::ObservedPairGap;

pub(crate) fn endpoints<'g>(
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
    module_names: &HashSet<&str>,
    modules: &Table<ModuleId, Module>,
    packages: &Table<PackageId, Package>,
    imports: &[Import],
    is_rust_facade: bool,
) {
    if gaps.is_empty() {
        return;
    }
    let module_packages: HashMap<&str, &str> = modules
        .iter()
        .filter_map(|(_, module)| Some((module.name(), packages.get(module.package())?.name())))
        .collect();
    let edges = endpoints(
        gaps,
        imports,
        module_names,
        &module_packages,
        is_rust_facade,
    )
    .collect();
    let cycles = cycles(&edges, |name| {
        module_names.contains(name).then(|| name.to_owned())
    });
    let members: Vec<_> = gaps
        .iter()
        .map(|gap| shared_cycle(&cycles, gap.source.as_str(), gap.target.as_str()))
        .collect();
    for (gap, cycle) in gaps.iter_mut().zip(members) {
        gap.module_cycle = cycle;
    }
}

pub(crate) fn cycles<N: Copy + Ord, M>(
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

pub(crate) fn shared_cycle<N: Ord, M>(
    cycles: &BTreeMap<N, Arc<[M]>>,
    from: N,
    to: N,
) -> Option<Arc<[M]>> {
    let cycle = cycles.get(&from)?;
    Arc::ptr_eq(cycle, cycles.get(&to)?).then(|| Arc::clone(cycle))
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn joined_profile_recomputes_pair_gap_module_cycle_across_parts() {
        let mut part_a = crate::graph::join::tests::first();
        let mut part_b = crate::graph::join::tests::second();
        let template = part_a.imports()[0].clone();
        part_a.imports.clear();
        let (a_mod, b_mod) = {
            let mut names = part_a.module_rows().map(|(_, m)| m.name().to_owned());
            (names.next().unwrap(), names.next().unwrap())
        };
        part_a
            .observed
            .pair_gaps
            .push(crate::observed::ObservedPairGap {
                id: "GAP-AB".to_owned(),
                source: a_mod.clone(),
                target: b_mod.clone(),
                dispatch: false,
                execution: false,
                no_name_route: false,
                module_cycle: None,
            });
        part_b.imports.push(Import {
            source_module: b_mod.clone(),
            target_module: a_mod.clone(),
            resolved: crate::imports::Resolved::Local,
            ..template
        });
        let joined = crate::Graph::join(vec![part_a, part_b]).expect("same profile joins");
        let gap = joined
            .observed()
            .pair_gaps
            .iter()
            .find(|g| g.id == "GAP-AB")
            .expect("pair gap kept");
        let cycle = gap
            .module_cycle
            .as_ref()
            .expect("module cycle recomputed across joined parts");
        assert!(cycle.contains(&a_mod) && cycle.contains(&b_mod));
    }
}
