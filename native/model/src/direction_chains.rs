// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The shortest written import paths for indirect dependency rules (AD-1085).

use std::collections::{BTreeMap, HashMap};

use archkeel_contract::ForbiddenDependency;

use crate::imports::Import;
use crate::model::Model;
use crate::selection::Selection;

/// The first import of each pair of modules, by id: the hops that a chain can use.
type Hops<'m> = BTreeMap<&'m str, BTreeMap<&'m str, &'m Import>>;

/// The modules of the source side that reach the target side only through other modules.
pub(super) fn chain_starts<'m>(
    sources: &Selection<'_>,
    fewest: &HashMap<&'m str, usize>,
) -> Vec<(&'m str, usize)> {
    let starts = HashMap::iter(fewest).filter(|(m, n)| **n >= 2 && sources.matches(m));
    starts.map(|(module, length)| (*module, *length)).collect()
}

/// The imports that a chain can use: a module of the model, no self import, and `TYPE_CHECKING`
/// only when the rule counts it.
pub(super) fn hop_table<'m>(
    model: &'m Model,
    rule: &ForbiddenDependency,
    imports: &'m [Import],
) -> Hops<'m> {
    let mut next: Hops<'m> = BTreeMap::new();
    for import in imports {
        let (from, to) = (Import::source_module(import), Import::target_module(import));
        let hidden = import.under_type_checking() && !rule.include_type_checking();
        if !model.selects(from) || from == to || hidden {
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
pub(super) fn fewest_imports<'m>(
    next: &Hops<'m>,
    target: &Selection<'_>,
) -> HashMap<&'m str, usize> {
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
pub(super) fn chain_from<'m>(
    start: &'m str,
    length: usize,
    next: &Hops<'m>,
    fewest: &HashMap<&'m str, usize>,
    target: &Selection<'_>,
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
