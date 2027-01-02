// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Derive a single graph from the admitted collector reply.

use std::collections::{HashMap, HashSet};

use archkeel_admission::Ingested;
use archkeel_facts::envelope::Facts;
use archkeel_facts::profile_traits::AnalysisCapabilities;

use super::{pair_cycles, part, profiles, DoorInventory, Graph, Origin};
use crate::constructs::Constructs;
use crate::cycles::Cycle;
use crate::door_reach::{self, TrojanHorses};
use crate::edges::StaticFacades;
use crate::gap_class::{self, Class};
use crate::ids::{ModuleId, PackageId, Table};
use crate::imports::{self, Import};
use crate::modules::{self, Module, Package};
use crate::needs::Needs;
use crate::reason::Reason;
use crate::settings::{Producer, Settings};
use crate::{coverage, cycles, edges, observed, topology};

fn cycles_for_inputs(
    modules: &Table<ModuleId, Module>,
    packages: &Table<PackageId, Package>,
    facts: &Facts,
    settings: &Settings,
    imports: &[Import],
    configurations: Option<&[std::ops::Range<usize>]>,
    static_facades: bool,
) -> Vec<Cycle> {
    if let Some(configurations) = configurations {
        let tail = configurations.last().map_or(imports.len(), |r| r.end);
        let extra = &imports[tail..];
        cycles::compiled(
            modules,
            packages,
            &facts.files,
            settings,
            configurations
                .iter()
                .map(|range| imports[range.clone()].iter().chain(extra)),
            StaticFacades::Uniform(static_facades),
        )
    } else {
        cycles::from_imports(
            modules,
            packages,
            imports,
            settings,
            StaticFacades::Uniform(static_facades),
        )
    }
}

impl Graph {
    /// Derive the reply part for a run with `needs`: a need that reads the symbols adds the
    /// symbol table (AD-512), when the collector of the profile states symbol facts.
    pub fn derive_for(
        reply: &Ingested,
        settings: Settings,
        needs: &Needs,
        reach: TrojanHorses,
    ) -> Result<Graph, Reason> {
        let facts = profiles::admitted(reply, &settings)?;
        let mut graph = Self::from_facts(
            facts,
            reply.analysis_capabilities(),
            settings,
            reach,
            reply.linked(),
        )?;
        graph.linked = reply.linked();
        if !reply.linked() {
            graph.observed.scope_premise = None;
        }
        if needs.symbols() && graph.observed.analysis.symbol_facts {
            graph.symbols = Some(crate::symbol_table::derive(
                facts,
                &graph.modules,
                graph.observed.analysis.symbol_sites,
            ));
        }
        if needs.published() {
            graph.published = Some(crate::published_items::items(facts, reply.linked()));
        }
        Ok(graph)
    }

    pub(crate) fn from_facts(
        facts: &Facts,
        analysis: AnalysisCapabilities,
        settings: Settings,
        mut trojan_horses: TrojanHorses,
        linked: bool,
    ) -> Result<Graph, Reason> {
        let settings = settings.bound(facts.own_adapter());
        let (modules, packages) = modules::tables(&facts.files)?;
        // AD-664: the declared reach of the trojan horses; a declared gap names no unresolved import.
        let written_doors = if linked && settings.producer() == Producer::Trusted {
            facts.written_sites.as_ref().map(DoorInventory::read)
        } else {
            None
        };
        let (split, configuration_imports) =
            import_inputs(facts, analysis, written_doors.as_ref(), &mut trojan_horses);
        let builtins = imports::builtins(facts, &settings, &split.imports);
        let (module_edges, package_edges) = edges::both(&facts.files, &split.imports, &settings);
        let module_measured = topology::modules(&modules, &module_edges, &split.macro_bodies);
        let package_measured = topology::packages(&packages, &package_edges);
        let static_facades = analysis.static_facade_reexports;
        let cycles = cycles_for_inputs(
            &modules,
            &packages,
            facts,
            &settings,
            &split.imports,
            configuration_imports.as_deref(),
            static_facades,
        );
        // AD-564: each gap has one class; the state, the gap rows and the scope facts read it.
        let names: std::collections::HashSet<&str> =
            modules.iter().map(|(_, module)| module.name()).collect();
        let classes = gap_class::classes(&facts.coverage, &names);
        let whole = classes.iter().filter(|c| **c == Class::Whole).count();
        let live_target = match settings.producer() {
            Producer::Trusted if facts.profile_limits.is_some() => facts.runtime.target_source,
            Producer::Trusted | Producer::External => None,
        };
        let mut observed = observed::observed(facts, analysis, &classes, live_target);
        pair_cycles::measure_module_cycles(
            &mut observed.pair_gaps,
            &names,
            &modules,
            &packages,
            &split.imports,
            static_facades,
        );
        let windows = if settings.door_rules() {
            crate::gaps::windows(facts, &classes, &names)
        } else {
            std::collections::BTreeMap::new()
        };
        observed.effect_gaps = door_reach::narrowed(&trojan_horses, observed.effect_gaps, &windows);
        let gaps = crate::gaps::coverage_gaps(&facts.coverage, &classes, split.covered);
        let constructs = Constructs::derive(facts, &names);
        let (import_parts, evidence_parts) = part::indexes(facts, &split.imports);
        Ok(Graph {
            symbol_counts: modules::symbol_counts(facts, &modules),
            modules,
            packages,
            incomplete: coverage::incomplete(&facts.coverage, whole, split.unknown.len()),
            gaps,
            windows,
            linked: false,
            settings,
            imports: split.imports,
            fixed_runtime_loads: split.fixed_runtime_loads,
            names: split.names,
            macro_bodies: split
                .macro_bodies
                .iter()
                .map(|body| {
                    (
                        body.source_module().to_owned(),
                        body.target_module().to_owned(),
                    )
                })
                .collect(),
            published: None,
            module_edges,
            package_edges,
            module_measures: module_measured.measures,
            package_measures: package_measured.measures,
            cycles,
            observed,
            builtins,
            constructs,
            symbols: None,
            open_calls: super::open_calls::OpenCalls::of(facts),
            written_doors,
            joined_platform_coverage: Vec::new(),
            configuration_imports,
            trojan_horses,
            unresolved_imports: split.unknown,
            joined: false,
            lost_reach: false,
            profile_graphs: Vec::new(),
            module_profiles: std::collections::BTreeMap::new(),
            module_parts: std::collections::BTreeMap::new(),
            import_parts,
            evidence_parts,
            part_binding: Origin::Unbound,
            source_targets: part::source_targets(facts),
            origin_targets: std::collections::BTreeMap::new(),
        })
    }
}

/// Written imports from the syntax survey; when compiler facts exist, keep only module-level
/// imports omitted from every compiler configuration (AD-2406, #3263).
fn written_imports(
    facts: &Facts,
    analysis: AnalysisCapabilities,
    projected: Option<&[Import]>,
) -> Vec<Import> {
    let mut found = imports::split(facts, analysis.target_marks, std::iter::empty()).imports;
    found.retain(|import| import.written_binding() == Some(true));
    let Some(projected) = projected else {
        return found;
    };
    let evds: HashMap<_, _> = facts.evidence.iter().map(|e| (e.id.as_str(), e)).collect();
    let mut covered = HashSet::new();
    for import in projected.iter().filter(|i| i.written_name()) {
        for evd in import
            .evidence()
            .iter()
            .filter_map(|id| evds.get(id.as_str()))
        {
            let lines = evd.line..=evd.end_line.max(evd.line);
            covered.extend(lines.map(|l| (import.source_module(), evd.file.as_str(), l)));
        }
    }
    found.retain(|i| {
        i.published.module_level
            && !i.evidence().iter().any(|id| {
                evds.get(id.as_str()).is_some_and(|e| {
                    covered.contains(&(i.source_module(), e.file.as_str(), e.line))
                })
            })
    });
    found
}

fn import_inputs(
    facts: &Facts,
    analysis: AnalysisCapabilities,
    doors: Option<&DoorInventory>,
    trojan_horses: &mut TrojanHorses,
) -> (imports::Split, Option<Vec<std::ops::Range<usize>>>) {
    let (mut split, ranges) = if analysis.written_sites_required {
        let mut split = imports::Split::default();
        let ranges = match doors {
            Some(doors) if doors.configurations().next().is_none() => {
                split.imports = written_imports(facts, analysis, None);
                std::iter::once(0..split.imports.len()).collect()
            }
            Some(doors) => {
                let ranges = doors.project(facts, &mut split.imports);
                let extra = written_imports(facts, analysis, Some(&split.imports));
                split.imports.extend(extra);
                ranges
            }
            None => Vec::new(),
        };
        (split, Some(ranges))
    } else {
        let declared = trojan_horses.applied().iter().map(|item| item.gap.as_str());
        let mut split = imports::split(facts, analysis.target_marks, declared);
        split.imports.extend(trojan_horses.take_imports());
        (split, None)
    };
    split.names.declared = crate::published_items::declared(facts);
    (split, ranges)
}
