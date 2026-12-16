// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Find shortest paths in a supplied set of import edges.

use std::collections::{BTreeMap, HashMap};

use crate::graph::Graph;
use crate::imports::Import;
use crate::ownership::ModuleSelection;

/// The first import of each pair of modules, by id: the hops that a chain can use.
type Hops<'m> = BTreeMap<&'m str, BTreeMap<&'m str, &'m Import>>;

/// Keep the shortest indirect path per source. A direct path disqualifies
/// that source in its configuration only. Ties use configuration order,
/// module name and import ID.
pub fn shortest_import_chains<'m>(
    graph: &'m Graph,
    source: ModuleSelection<'_>,
    target: ModuleSelection<'_>,
    include_type_checking: bool,
) -> BTreeMap<&'m str, Vec<&'m Import>> {
    let mut chains = BTreeMap::new();
    for (_, imports) in graph.import_sets() {
        let next = hop_table(
            imports
                .iter()
                .filter(|import| include_type_checking || !import.under_type_checking()),
        );
        let fewest = fewest_imports(&next, target);
        for (&start, &length) in &fewest {
            if length < 2 || !source.matches(start) {
                continue;
            }
            let best: &mut Vec<_> = chains.entry(start).or_default();
            if best.is_empty() || length < best.len() {
                *best = chain_from(start, length, &next, &fewest, target);
            }
        }
    }
    chains
}

fn hop_table<'m>(imports: impl Iterator<Item = &'m Import>) -> Hops<'m> {
    let mut next: Hops<'m> = BTreeMap::new();
    for import in imports {
        let (from, to) = (Import::source_module(import), Import::target_module(import));
        if from == to {
            continue;
        }
        let by_target = BTreeMap::entry(&mut next, from).or_default();
        let hop = BTreeMap::entry(by_target, to).or_insert(import);
        if Import::id(import) < Import::id(hop) {
            *hop = import;
        }
    }
    next
}

/// For each module, the fewest imports to a module of the target side (a breadth-first walk
/// against the direction of the imports). A module of the target side can have a count too.
fn fewest_imports<'m>(next: &Hops<'m>, target: ModuleSelection<'_>) -> HashMap<&'m str, usize> {
    let mut preceding: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (from, hops) in next {
        for to in hops.keys() {
            Vec::push(BTreeMap::entry(&mut preceding, to).or_default(), from);
        }
    }
    let mut fewest: HashMap<&str, usize> = HashMap::new();
    let mut level: Vec<&str> = BTreeMap::iter(next)
        .filter(|(_, hops)| hops.keys().any(|to| target.matches(to)))
        .map(|(from, _)| *from)
        .collect();
    for count in 1.. {
        if level.is_empty() {
            break;
        }
        let mut upstream = Vec::new();
        for module in level {
            if fewest.insert(module, count).is_none() {
                upstream.extend(
                    BTreeMap::get(&preceding, module)
                        .into_iter()
                        .flatten()
                        .copied(),
                );
            }
        }
        level = upstream
            .into_iter()
            .filter(|module| !fewest.contains_key(module))
            .collect();
    }
    fewest
}

/// The chain of `length` imports from `start`: at each module, the smallest name that is one
/// import closer to the target side.
fn chain_from<'m>(
    start: &'m str,
    length: usize,
    next: &Hops<'m>,
    fewest: &HashMap<&'m str, usize>,
    target: ModuleSelection<'_>,
) -> Vec<&'m Import> {
    let (mut chain, mut at) = (Vec::new(), start);
    for left in (1..=length).rev() {
        let closer = |to: &str| {
            if left == 1 {
                target.matches(to)
            } else {
                HashMap::get(fewest, to) == Some(&(left - 1))
            }
        };
        let step = BTreeMap::get(next, at)
            .into_iter()
            .flatten()
            .find(|(to, _)| closer(to));
        let Some((to, import)) = step else { break };
        Vec::push(&mut chain, *import);
        at = to;
    }
    chain
}
