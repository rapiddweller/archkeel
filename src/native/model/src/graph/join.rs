// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The graph of a system of several parts of ONE profile: the derived graphs of the parts, joined. The Model owns
//! the topology, so the union, the one re-resolution and the recomputed edges and cycles live here.
//!
//! Joins union the lists and re-resolve edges, measures, and cycles. Duplicate modules are refused.
//! A same-profile join keeps only common capabilities and limits. It uses the worst collection and runtime states.
//! Every part must be linked for the joined graph to be linked. Part-only authority, including written doors,
//! stays absent so dependent rules hold UNKNOWN. A single part joins to itself unchanged.

use std::collections::HashSet;

use archkeel_facts::envelope::{CollectionState, ScopeStates};

use super::Graph;
use crate::constructs::Constructs;
use crate::cycles;
use crate::door_reach::TrojanHorses;
use crate::edges;
use crate::graph_join::{distinct_modules, JoinRefusal};
use crate::imports::{self, Import, MacroBody};
use crate::modules;
use crate::observed::{Observed, Runtime};
use crate::reason::Reason;
use crate::settings::Settings;
use crate::topology;

/// The worse of two collection states of one stream: a stream is complete only when every part covered it, and a
/// stream that one part does not support is not supported for the system.
pub(crate) fn worse_state(a: CollectionState, b: CollectionState) -> CollectionState {
    use CollectionState::{Complete, NotRequested, Partial, Unsupported};
    let rank = |state| match state {
        Unsupported => 3,
        NotRequested => 2,
        Partial => 1,
        Complete => 0,
    };
    if rank(a) >= rank(b) {
        a
    } else {
        b
    }
}

/// The scope states of the system: each stream takes the worse state of the parts; a part that states none leaves none.
fn joined_states(parts: &[Graph]) -> Option<ScopeStates> {
    let mut states = parts.iter().map(|part| part.observed.scope_states);
    let first = states.next()??;
    states.try_fold(first, |joined, state| {
        let state = state?;
        Some(ScopeStates {
            source: worse_state(joined.source, state.source),
            windows: worse_state(joined.windows, state.windows),
            source_calls: worse_state(joined.source_calls, state.source_calls),
        })
    })
}

/// The worst of two runtime checks: a mismatch outranks an unread requirement, which outranks a satisfied one.
pub(crate) fn worst_runtime(a: Runtime, b: Runtime) -> Runtime {
    match (a, b) {
        (Runtime::Mismatch, _) | (_, Runtime::Mismatch) => Runtime::Mismatch,
        (Runtime::Unread, _) | (_, Runtime::Unread) => Runtime::Unread,
        (Runtime::Satisfied, Runtime::Satisfied) => Runtime::Satisfied,
    }
}

/// The imports of the parts, unchanged: the edges follow from the union of the module names.
fn imports_of(parts: &mut [Graph]) -> Result<Vec<Import>, JoinRefusal> {
    let names: Vec<Vec<&str>> = parts
        .iter()
        .map(|part| {
            part.modules
                .iter()
                .map(|(_, module)| module.name())
                .collect()
        })
        .collect();
    distinct_modules(&names)?;
    Ok(parts
        .iter_mut()
        .flat_map(|part| std::mem::take(&mut part.imports))
        .collect())
}

fn distinct_group_modules(groups: &[Graph]) -> Result<(), JoinRefusal> {
    let names: Vec<Vec<&str>> = groups
        .iter()
        .map(|group| {
            group
                .modules
                .iter()
                .map(|(_, module)| module.name())
                .collect()
        })
        .collect();
    distinct_modules(&names)
}

/// The names that the records bind and the platform names of the groups, united.
fn names_and_builtins(groups: &[Graph]) -> (imports::Names, Vec<String>) {
    let mut named = imports::Names::default();
    let mut builtins: Vec<String> = Vec::new();
    for group in groups {
        named.extend(group.names.clone());
        let new: Vec<String> = group
            .builtins
            .iter()
            .filter(|builtin| !builtins.contains(*builtin))
            .cloned()
            .collect();
        builtins.extend(new);
    }
    (named, builtins)
}

/// The macro bodies of the parts, as the topology reads them.
fn macro_bodies_of(pairs: &[(String, String)]) -> Vec<MacroBody> {
    pairs
        .iter()
        .map(|(source, target)| MacroBody {
            source_module: source.clone(),
            target_module: target.clone(),
        })
        .collect()
}

/// The scan facts of the joined system: lists unite, conjunctions hold for every part, the runtime is the worst, and
/// each authority that exists only for the part that produced it is absent.
fn joined_observed(parts: &[Graph]) -> Observed {
    let mut observed = parts[0].observed.clone();
    for part in &parts[1..] {
        let other = &part.observed;
        observed
            .excluded_sources
            .extend(other.excluded_sources.iter().cloned());
        observed
            .namespace_packages
            .extend(other.namespace_packages.iter().cloned());
        observed.pair_gaps.extend(other.pair_gaps.iter().cloned());
        observed
            .effect_gaps
            .extend(other.effect_gaps.iter().cloned());
        observed
            .dynamic_imports
            .extend(other.dynamic_imports.iter().cloned());
        observed
            .runtime_load_gaps
            .extend(other.runtime_load_gaps.iter().cloned());
        observed
            .owned_files
            .extend(other.owned_files.iter().cloned());
        for (pair, whole) in &other.named_sites {
            let slot = observed.named_sites.entry(pair.clone()).or_insert(*whole);
            *slot &= *whole;
        }
        observed.git_unknown |= other.git_unknown;
        observed.runtime = worst_runtime(observed.runtime, other.runtime);
        observed
            .constructs
            .retain(|kind| other.constructs.contains(kind));
        observed.construct_selectors &= other.construct_selectors;
        observed.symbol_feature &= other.symbol_feature;
        observed.inventory_complete &= other.inventory_complete;
        observed.scope_receipt &= other.scope_receipt;
    }
    // The statements of one profile are the same in every part; a part that differs or states none leaves none.
    let limits = parts[0].observed.profile_limits;
    if parts
        .iter()
        .any(|part| part.observed.profile_limits != limits)
    {
        observed.profile_limits = None;
    }
    observed.scope_premise = None;
    // The page loads of every part: the windows of the page boundary derive from them when the model is built.
    let loads: Vec<_> = parts
        .iter()
        .flat_map(|part| part.observed.page_loads.iter().flatten().cloned())
        .collect();
    observed.page_loads = parts
        .iter()
        .any(|part| part.observed.page_loads.is_some())
        .then_some(loads);
    observed.rust_indirect_calls = None;
    observed.scope_states = joined_states(parts);
    observed
}

/// The refusals that no union can answer: a part with one import set for each build configuration.
fn admit(parts: &[Graph]) -> Result<(), JoinRefusal> {
    if let Some(part) = parts
        .iter()
        .position(|part| part.configuration_imports.is_some())
    {
        return Err(JoinRefusal::PerConfigurationImports { part });
    }
    Ok(())
}

impl Graph {
    pub(super) fn joined_platform_coverage(
        parts: &[Self],
    ) -> Vec<archkeel_facts::door::PlatformGap> {
        let mut rows: Vec<_> = parts
            .iter()
            .flat_map(|part| part.platform_coverage().iter().cloned())
            .collect();
        rows.sort_unstable();
        rows.dedup();
        rows
    }

    /// Join the derived graphs of the parts of a system. Parts of one profile are joined into one graph; a system of
    /// several profiles keeps one such graph for each profile and adds a union that holds the topology only.
    ///
    /// # Errors
    /// No part, a module held by two parts, a part with one import set for each build configuration, or more rows
    /// than a table holds: each is a named refusal, never a reduced scope.
    pub fn join(parts: Vec<Graph>) -> Result<Graph, JoinRefusal> {
        if parts.is_empty() {
            return Err(JoinRefusal::NoParts);
        }
        let mut groups: Vec<(String, Vec<Graph>)> = Vec::new();
        for part in parts {
            let profile = part.settings.profile_name().to_owned();
            match groups.iter_mut().find(|(known, _)| *known == profile) {
                Some((_, held)) => held.push(part),
                None => groups.push((profile, vec![part])),
            }
        }
        let mut graphs = Vec::with_capacity(groups.len());
        for (_, held) in groups {
            graphs.push(Self::join_profile(held)?);
        }
        if graphs.len() == 1 {
            return Ok(graphs.remove(0));
        }
        Self::mixed(graphs)
    }

    /// The union of graphs of several profiles: the topology (modules, packages, imports, edges, cycles, gaps). The
    /// evidence of each profile stays in its own graph, which this graph holds.
    fn mixed(groups: Vec<Graph>) -> Result<Graph, JoinRefusal> {
        distinct_group_modules(&groups)?;
        let capacity = |reason: Reason| JoinRefusal::Capacity(reason.to_string());
        let (modules, packages) = modules::union(
            &groups
                .iter()
                .map(|group| (&group.modules, &group.packages))
                .collect::<Vec<_>>(),
        )
        .map_err(capacity)?;
        let settings = Settings::joined(
            &groups
                .iter()
                .map(|group| &group.settings)
                .collect::<Vec<_>>(),
        )
        .ok_or(JoinRefusal::NoParts)?;
        let imports: Vec<Import> = groups
            .iter()
            .flat_map(|group| group.imports.iter().cloned())
            .collect();
        let macro_bodies: Vec<(String, String)> = groups
            .iter()
            .flat_map(|group| group.macro_bodies.iter().cloned())
            .collect();
        let bodies = macro_bodies_of(&macro_bodies);
        let module_names: HashSet<&str> = modules.iter().map(|(_, module)| module.name()).collect();
        let (module_edges, package_edges) = edges::of_names(&module_names, &imports, &settings);
        let module_measured = topology::modules(&modules, &module_edges, &bodies);
        let package_measured = topology::packages(&packages, &package_edges);
        let module_profiles = super::profiles::module_profiles_of(&groups);
        let (origin_targets, import_parts, evidence_parts) = super::part::join_graphs(&groups);
        let module_parts = groups
            .iter()
            .flat_map(|group| group.module_parts.clone())
            .collect();
        let facade_modules: HashSet<&str> = groups
            .iter()
            .filter(|group| group.observed().analysis().static_facade_reexports)
            .flat_map(|group| group.modules.iter().map(|(_, module)| module.name()))
            .collect();
        let cycles = cycles::from_imports(&modules, &packages, &imports, &settings, |module| {
            facade_modules.contains(module)
        });
        let (named, builtins) = names_and_builtins(&groups);
        Ok(Graph {
            modules,
            packages,
            incomplete: groups.iter().flat_map(|g| g.incomplete.clone()).collect(),
            gaps: groups.iter().flat_map(|g| g.gaps.clone()).collect(),
            windows: groups.iter().flat_map(|g| g.windows.clone()).collect(),
            linked: groups.iter().all(Graph::linked),
            settings,
            imports,
            fixed_runtime_loads: groups
                .iter()
                .flat_map(|g| g.fixed_runtime_loads.clone())
                .collect(),
            names: named,
            macro_bodies,
            published: groups.iter().try_fold(Vec::new(), |mut all, group| {
                all.extend(group.published.clone()?);
                Some(all)
            }),
            module_edges,
            package_edges,
            module_measures: module_measured.measures,
            package_measures: package_measured.measures,
            symbol_counts: None,
            cycles,
            observed: joined_observed(&groups),
            builtins,
            // The sites are keyed by module: the union serves a rule over modules of any profile. The flags, the
            // capabilities and the limit stay in the graph of each profile (`constructs_under`).
            constructs: Constructs::joined(
                groups
                    .iter()
                    .map(|group| group.constructs.clone())
                    .collect(),
            ),
            symbols: None,
            written_doors: None,
            joined_platform_coverage: Self::joined_platform_coverage(&groups),
            configuration_imports: None,
            trojan_horses: TrojanHorses::default(),
            unresolved_imports: groups
                .iter()
                .flat_map(|g| g.unresolved_imports.clone())
                .collect(),
            joined: true,
            lost_reach: groups.iter().any(|g| g.lost_reach),
            module_profiles,
            module_parts,
            import_parts,
            evidence_parts,
            part_binding: super::part::Origin::Unknown,
            source_targets: Default::default(),
            origin_targets,
            profile_graphs: groups,
        })
    }

    /// Join the graphs of the parts of ONE profile.
    fn join_profile(mut parts: Vec<Graph>) -> Result<Graph, JoinRefusal> {
        match parts.len() {
            0 => return Err(JoinRefusal::NoParts),
            1 => return Ok(parts.remove(0)),
            _ => {}
        }
        admit(&parts)?;
        let imports = imports_of(&mut parts)?;
        let capacity = |reason: Reason| JoinRefusal::Capacity(reason.to_string());
        let tables = modules::union(
            &parts
                .iter()
                .map(|part| (&part.modules, &part.packages))
                .collect::<Vec<_>>(),
        )
        .map_err(capacity)?;
        let (modules, packages) = tables;
        // No check that a module lies outside every namespace: each part was admitted under its own namespace when it
        // was derived (`Settings::admits`, tested in `eval/src/external_tests.rs:348`), and this set is their union.
        let settings =
            Settings::joined(&parts.iter().map(|part| &part.settings).collect::<Vec<_>>())
                .ok_or(JoinRefusal::NoParts)?;
        let macro_bodies: Vec<(String, String)> = parts
            .iter()
            .flat_map(|part| part.macro_bodies.iter().cloned())
            .collect();
        let bodies = macro_bodies_of(&macro_bodies);
        let names: HashSet<&str> = modules.iter().map(|(_, module)| module.name()).collect();
        let (module_edges, package_edges) = edges::of_names(&names, &imports, &settings);
        let module_measured = topology::modules(&modules, &module_edges, &bodies);
        let package_measured = topology::packages(&packages, &package_edges);
        let mut observed = joined_observed(&parts);
        let static_facades = observed.analysis().static_facade_reexports;
        let cycles =
            cycles::from_imports(&modules, &packages, &imports, &settings, |_| static_facades);
        super::pair_cycles::measure_module_cycles(
            &mut observed.pair_gaps,
            &names,
            &modules,
            &packages,
            &imports,
            static_facades,
        );
        // The system is linked only when every part is: one saved reply cannot lend its coverage to the others.
        let linked = parts.iter().all(Graph::linked);
        let lost_reach = parts.iter().any(|part| {
            !part.trojan_horses.applied().is_empty() || !part.trojan_horses.problems().is_empty()
        });
        let symbols = parts.iter().all(|part| part.symbols.is_some()).then(|| {
            let tables = parts
                .iter_mut()
                .filter_map(|part| part.symbols.take())
                .collect();
            crate::symbols::Symbols::join(tables)
        });
        let joined_platform_coverage = Self::joined_platform_coverage(&parts);
        let (origin_targets, import_parts, evidence_parts) = super::part::join_graphs(&parts);
        let module_parts = parts
            .iter()
            .flat_map(|part| part.module_parts.clone())
            .collect();
        let (named, builtins, incomplete, gaps, windows, loads, unresolved, constructs, published) =
            merge_part_fields(parts);
        Ok(Graph {
            modules,
            packages,
            incomplete,
            gaps,
            windows,
            linked,
            settings,
            imports,
            fixed_runtime_loads: loads,
            names: named,
            macro_bodies,
            published,
            module_edges,
            package_edges,
            module_measures: module_measured.measures,
            package_measures: package_measured.measures,
            symbol_counts: None,
            cycles,
            observed,
            builtins,
            constructs,
            symbols,
            written_doors: None,
            joined_platform_coverage,
            configuration_imports: None,
            trojan_horses: TrojanHorses::default(),
            unresolved_imports: unresolved,
            joined: true,
            lost_reach,
            profile_graphs: Vec::new(),
            module_profiles: std::collections::BTreeMap::new(),
            module_parts,
            import_parts,
            evidence_parts,
            part_binding: super::part::Origin::Unknown,
            source_targets: Default::default(),
            origin_targets,
        })
    }
}

#[allow(clippy::type_complexity)]
fn merge_part_fields(
    parts: Vec<Graph>,
) -> (
    imports::Names,
    Vec<String>,
    Vec<crate::coverage::Incomplete>,
    Vec<crate::gaps::CoverageGap>,
    std::collections::BTreeMap<String, crate::gaps::Window>,
    Vec<crate::FixedRuntimeLoad>,
    Vec<crate::imports::UnresolvedImport>,
    Constructs,
    Option<Vec<crate::published_items::PublicItem>>,
) {
    let mut named = imports::Names::default();
    let mut builtins: Vec<String> = Vec::new();
    let (mut incomplete, mut gaps, mut windows, mut loads, mut unresolved) = (
        Vec::new(),
        Vec::new(),
        std::collections::BTreeMap::new(),
        Vec::new(),
        Vec::new(),
    );
    let (mut constructs, mut published) = (Vec::new(), Some(Vec::new()));
    for part in parts {
        named.extend(part.names);
        constructs.push(part.constructs);
        published = published.zip(part.published).map(|(mut all, items)| {
            all.extend(items);
            all
        });
        let new: Vec<String> = part
            .builtins
            .into_iter()
            .filter(|builtin| !builtins.contains(builtin))
            .collect();
        builtins.extend(new);
        incomplete.extend(part.incomplete);
        gaps.extend(part.gaps);
        windows.extend(part.windows);
        loads.extend(part.fixed_runtime_loads);
        unresolved.extend(part.unresolved_imports);
    }
    (
        named,
        builtins,
        incomplete,
        gaps,
        windows,
        loads,
        unresolved,
        Constructs::joined(constructs),
        published,
    )
}

#[cfg(test)]
#[path = "join_tests.rs"]
pub(super) mod tests;
