// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The gaps between two modules (#953, AD-357) and the rules that each gap can change (slice
//! S7, AD-384).
//!
//! The host can drop a pair when the contract allows it and it closes no cycle. The core still
//! holds each rule whose reading can change, for kept and dropped gaps (AD-384, AD-418).
//! An unobserved end can stand for a module that the scan did not see.

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

use archkeel_facts::profile_traits::PairGapDrop;

use archkeel_contract::{
    Component, ComponentLabel, Contract, CycleLevel, NoComponentCycles, Rule, RuleKind,
};

use crate::coverage::PairOrigin;
use crate::graph::Graph;
use crate::ids::{ComponentId, Table};
use crate::imports::Resolved;
use crate::observed::ObservedPairGap;
use crate::ownership::{claims, in_scope, owner_of};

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
    pub owned: [bool; 2],
    /// The target module imports an external package: it can re-export it.
    pub target_external: bool,
    /// The gap is about internal dispatch only.
    pub dispatch: bool,
    /// The gap leaves only the effects of executing an impl unknown.
    pub execution: bool,
    /// The gap does not hide a written source name.
    pub no_name_route: bool,
    /// Contract rule positions whose scope intersects a possible cycle through this pair.
    pub cycle_rules: Vec<usize>,
}

/// The pair gaps of a run, classified one time per model.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pairs {
    /// Pairs for which the drop policy found no declared grant.
    pub kept: Vec<PairGap>,
    /// The gaps that the drop rule drops for a profile whose host drops them. The drop rule reads
    /// the selector texts, not the sides of a rule (AD-384 point 4), so a dropped gap still holds
    /// each rule whose reading it can change (`dropped_gaps.rs`, AD-418).
    pub dropped: Vec<PairGap>,
}

impl PairGap {
    /// The observed kind of this unresolved pair.
    pub fn origin(&self) -> PairOrigin {
        origin(self.observed, self.execution, self.dispatch)
    }
}

/// The pair gaps of a run: the drop rule of the host decides which it keeps.
pub(crate) fn pairs(
    contract: &Contract,
    components: &Table<ComponentId, Component>,
    graph: &Graph,
) -> Pairs {
    let gaps = &graph.observed().pair_gaps;
    if gaps.is_empty() {
        return Pairs::default();
    }
    let modules: HashSet<&str> = graph.modules().iter().map(|(_, m)| m.name()).collect();
    let external: HashSet<&str> = graph
        .imports()
        .iter()
        .filter(|import| matches!(import.resolved, Resolved::External(_)))
        .map(|import| import.source_module())
        .collect();
    let owner = |module: &str| owner_of(components, module);
    let cyclic = Cyclic::of(contract, components, graph, gaps);
    // `drop_allowed_pair_gaps` drops only for a profile whose host drops (`pair_gaps.py:66`).
    let drops = graph.observed().analysis.pair_gap_drop == PairGapDrop::Allowed;
    let mut found = Pairs::default();
    for ObservedPairGap {
        source,
        target,
        dispatch,
        execution,
        no_name_route,
        id,
    } in gaps
    {
        let ends = [owner(source), owner(target)];
        let pair = (source.as_str(), target.as_str());
        let component_pair = ends[0].zip(ends[1]).filter(|(from, to)| from != to);
        let dropped = match ends {
            [Some(from), Some(to)] if drops => {
                let (from_row, to_row) = (components.get(from), components.get(to));
                let crossing = from_row
                    .zip(to_row)
                    .is_some_and(|(f, t)| requires_plainly(f, t));
                !named(contract, [source, target])
                    && !cyclic.module.returns.contains(&pair)
                    && (from == to || (crossing && !cyclic.component.returns.contains(&(from, to))))
            }
            _ => false,
        };
        let gap = PairGap {
            id: id.clone(),
            source: source.clone(),
            target: target.clone(),
            observed: modules.contains(source.as_str()) && modules.contains(target.as_str()),
            owned: ends.map(|end| end.is_some()),
            target_external: external.contains(target.as_str()),
            dispatch: *dispatch,
            execution: *execution,
            no_name_route: *no_name_route,
            cycle_rules: cyclic
                .module
                .rules_for(pair)
                .chain(
                    component_pair
                        .into_iter()
                        .flat_map(|pair| cyclic.component.rules_for(pair)),
                )
                .collect(),
        };
        if dropped {
            found.dropped.push(gap);
        } else {
            found.kept.push(gap);
        }
    }
    found
}

/// The pairs `(x, y)` of each active cycle level where `y` reaches `x`: with the edge `x -> y`,
/// one cycle group (`_cyclic`).
struct Cyclic<'g> {
    module: CycleScope<&'g str>,
    component: CycleScope<ComponentId>,
}

impl<'g> Cyclic<'g> {
    fn of(
        contract: &'g Contract,
        components: &Table<ComponentId, Component>,
        graph: &'g Graph,
        gaps: &'g [ObservedPairGap],
    ) -> Self {
        let mut module_rules = Vec::new();
        let mut component_rules = Vec::new();
        for (index, rule) in contract.rules().iter().enumerate() {
            if let Rule::NoComponentCycles(cycle) = rule {
                let rules = match cycle.level() {
                    CycleLevel::Module => &mut module_rules,
                    CycleLevel::Component => &mut component_rules,
                };
                rules.push((index, NoComponentCycles::components(cycle).as_deref()));
            }
        }
        let mut edges: BTreeSet<(&'g str, &'g str)> = graph
            .imports()
            .iter()
            .map(|import| (import.source_module(), import.target_module()))
            .collect();
        edges.extend(
            gaps.iter()
                .map(|gap| (gap.source.as_str(), gap.target.as_str())),
        );
        let module = CycleScope::of(
            &edges,
            gaps.iter().map(|gap| gap.target.as_str()).collect(),
            module_rules,
            |labels| {
                let selected: Vec<_> = components
                    .iter()
                    .filter(|(_, component)| labels.contains(component.label()))
                    .map(|(_, component)| component)
                    .collect();
                graph
                    .modules()
                    .iter()
                    .map(|(_, module)| module.name())
                    .filter(|name| selected.iter().any(|component| claims(component, name)))
                    .collect()
            },
        );
        let component = if !component_rules.is_empty() {
            let owner = |module: &str| owner_of(components, module);
            let parts: BTreeSet<(ComponentId, ComponentId)> = edges
                .iter()
                .filter_map(|(s, t)| Some((owner(s)?, owner(t)?)))
                .filter(|(source, target)| source != target)
                .collect();
            let starts = gaps.iter().filter_map(|gap| owner(&gap.target)).collect();
            CycleScope::of(&parts, starts, component_rules, |labels| {
                components
                    .iter()
                    .filter(|(_, component)| labels.contains(component.label()))
                    .map(|(id, _)| id)
                    .collect()
            })
        } else {
            CycleScope::empty()
        };
        Cyclic { module, component }
    }
}

type RuleScope<T> = (usize, Option<T>);

struct CycleScope<N> {
    returns: HashSet<(N, N)>,
    rules: Vec<RuleScope<HashSet<N>>>,
}

impl<N: Copy + Eq + std::hash::Hash + Ord> CycleScope<N> {
    fn empty() -> Self {
        Self {
            returns: HashSet::new(),
            rules: Vec::new(),
        }
    }

    fn of(
        edges: &BTreeSet<(N, N)>,
        mut starts: BTreeSet<N>,
        rules: Vec<RuleScope<&[ComponentLabel]>>,
        selected: impl Fn(&[ComponentLabel]) -> BTreeSet<N>,
    ) -> Self {
        let scopes: Vec<_> = rules
            .into_iter()
            .map(|(rule, scope)| {
                let scope = scope.map(&selected);
                starts.extend(scope.iter().flatten().copied());
                (rule, scope)
            })
            .collect();
        if scopes.is_empty() {
            return Self::empty();
        }
        let returns = reach(edges, &starts);
        let mut rules = Vec::new();
        for (rule, scope) in scopes {
            let Some(scope) = scope else {
                rules.push((rule, None));
                continue;
            };
            // A selected member is on the same cycle only if it can reach the target and return.
            let targets = returns
                .iter()
                .filter(|&&(target, member)| {
                    scope.contains(&member) && returns.contains(&(member, target))
                })
                .map(|&(target, _)| target)
                .collect();
            rules.push((rule, Some(targets)));
        }
        Self { returns, rules }
    }

    fn rules_for(&self, pair: (N, N)) -> impl Iterator<Item = usize> + '_ {
        let returns = self.returns.contains(&pair);
        self.rules.iter().filter_map(move |(rule, scope)| {
            (returns && scope.as_ref().is_none_or(|nodes| nodes.contains(&pair.1))).then_some(*rule)
        })
    }
}

/// Each `(x, start)` where `start` reaches `x` in one or more steps. The walk is a queue, so no
/// depth reaches the call stack.
fn reach<N: Copy + Eq + std::hash::Hash + Ord>(
    edges: &BTreeSet<(N, N)>,
    starts: &BTreeSet<N>,
) -> HashSet<(N, N)> {
    let mut successors: HashMap<N, Vec<N>> = HashMap::new();
    for &(source, target) in edges {
        successors.entry(source).or_default().push(target);
    }
    let mut found = HashSet::new();
    for &start in starts {
        let mut seen: HashSet<N> = HashSet::new();
        let mut queue: VecDeque<N> = successors
            .get(&start)
            .into_iter()
            .flatten()
            .copied()
            .collect();
        while let Some(node) = queue.pop_front() {
            if seen.insert(node) {
                queue.extend(successors.get(&node).into_iter().flatten().copied());
            }
        }
        found.extend(seen.into_iter().map(|node| (node, start)));
    }
    found
}

/// True when `from` requires `to` with an entry without `through`.
fn requires_plainly(from: &Component, to: &Component) -> bool {
    from.requires()
        .iter()
        .flatten()
        .any(|required| required.component() == to.label() && required.through().is_empty())
}

/// `_named`: a rule names an end by a selector field, or the rule is of a kind that the drop
/// rule does not know.
fn named(contract: &Contract, ends: [&String; 2]) -> bool {
    contract.rules().iter().any(|rule| {
        let names: Vec<&str> = match rule {
            Rule::ForbiddenDependency(rule) => [rule.source(), rule.target()]
                .into_iter()
                .chain(rule.allowed_sources())
                .map(|s| s.as_text())
                .collect(),
            Rule::SiblingIsolation(rule) => rule.members().iter().map(|s| s.as_text()).collect(),
            other => return !EDGE_FREE.contains(&archkeel_contract::kind_of(other)),
        };
        names.iter().any(|name| {
            ends.iter()
                .any(|end| in_scope(end, name) || in_scope(name, end))
        })
    })
}

/// The kinds that the drop rule of the host knows as free of edges (`_EDGE_FREE`).
const EDGE_FREE: &[RuleKind] = &[
    RuleKind::CompleteAssignment,
    RuleKind::CompleteExternalScope,
    RuleKind::CompleteRequires,
    RuleKind::ExternalDependencyScope,
    RuleKind::ForbiddenConstruct,
    RuleKind::RootLayout,
    RuleKind::NoComponentCycles,
];

#[cfg(test)]
#[test]
fn cycle_candidates_follow_a_deep_chain_without_recursion() {
    let names: Vec<String> = (0..100_000).map(|n| format!("m{n}")).collect();
    let chain = names
        .windows(2)
        .map(|pair| (pair[0].as_str(), pair[1].as_str()))
        .collect();
    let last = names[names.len() - 1].as_str();
    assert!(reach(&chain, &["m0"].into()).contains(&(last, "m0")));
    assert!(!reach(&chain, &[last].into()).contains(&("m0", last)));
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
