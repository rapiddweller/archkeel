// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Assign unresolved import pairs and measure their possible cycles (AD-384).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use archkeel_contract::Component;

use crate::coverage::PairOrigin;
use crate::graph::pair_cycles::{cycles, endpoints, shared_cycle};
use crate::graph::Graph;
use crate::ids::{ComponentId, Table};
use crate::imports::Resolved;
use crate::observed::ObservedPairGap;
use crate::ownership::owner_of_table;

/// One pair gap and the facts of its two ends that a reading needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PairGap {
    /// The gap fact ID.
    pub(crate) id: String,
    /// The source module.
    pub(crate) source: String,
    /// The target module.
    pub(crate) target: String,
    /// Both ends are modules of the reply.
    pub(crate) observed: bool,
    /// The one owner of each end, or `None` for zero or many.
    pub(crate) owners: [Option<ComponentId>; 2],
    /// The target module imports an external package: it can re-export it.
    pub(crate) target_external: bool,
    /// The gap is about internal dispatch only.
    pub(crate) dispatch: bool,
    /// The gap leaves only the effects of executing an impl unknown.
    pub(crate) execution: bool,
    /// The gap does not hide a written source name.
    pub(crate) no_name_route: bool,
    /// Observed members of the possible module cycle through this pair, if one exists.
    pub(crate) module_cycle: Option<Arc<[String]>>,
    /// Members of the possible component cycle through this pair, if one exists.
    pub(crate) component_cycle: Option<Arc<[ComponentId]>>,
}

impl PairGap {
    /// The gap fact ID.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The source module.
    pub fn source(&self) -> &str {
        &self.source
    }

    /// The target module.
    pub fn target(&self) -> &str {
        &self.target
    }

    /// Whether both ends are modules of the reply.
    pub fn observed(&self) -> bool {
        self.observed
    }

    /// The one owner of each end, or `None` for zero or many.
    pub fn owners(&self) -> [Option<ComponentId>; 2] {
        self.owners
    }

    /// Whether the target module imports an external package and can re-export it.
    pub fn target_external(&self) -> bool {
        self.target_external
    }

    /// Whether the gap is about internal dispatch only.
    pub fn dispatch(&self) -> bool {
        self.dispatch
    }

    /// Whether the gap leaves only the effects of executing an impl unknown.
    pub fn execution(&self) -> bool {
        self.execution
    }

    /// Whether the gap hides no written source name.
    pub fn no_name_route(&self) -> bool {
        self.no_name_route
    }

    /// The observed members of the possible module cycle through this pair, if one exists.
    pub fn module_cycle(&self) -> Option<&[String]> {
        self.module_cycle.as_deref()
    }

    /// The members of the possible component cycle through this pair, if one exists.
    pub fn component_cycle(&self) -> Option<&[ComponentId]> {
        self.component_cycle.as_deref()
    }

    /// The observed kind of this unresolved pair.
    pub fn origin(&self) -> PairOrigin {
        origin(self.observed, self.execution, self.dispatch)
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
            .or_insert_with(|| owner_of_table(components, name))
    };
    let empty_packages: HashMap<&str, &str> = HashMap::new();
    let component_edges = endpoints(gaps, graph.imports(), &empty_packages, false)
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

/// Why a gap holds an interface rule (`Reads::Interface`), from its flags.
pub(crate) fn origin(observed: bool, execution: bool, dispatch: bool) -> PairOrigin {
    match (observed, execution, dispatch) {
        (false, _, _) => PairOrigin::UnobservedModule,
        (true, false, true) => PairOrigin::Dispatch,
        (true, false, false) => PairOrigin::NotExecutionOnly,
        (true, true, _) => PairOrigin::UnownedEnd,
    }
}
