// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The part of the model that only the reply and the settings give (slices S1 to S3): the
//! modules, packages, imports, edges, measures and cycles. It needs no contract, so a run whose
//! contract the core cannot use yet still has its rows. The core derives it one time per run.
//! The declared reach of the trojan horses of the root contract (AD-664) is the one contract input: it
//! adds declared imports, so the edges and the cycles read them.
//! The macro bodies are typed rows of the split (`MacroBody`): the fan counts of the modules
//! read them while the graph is derived, and nothing reads them after.

use std::collections::HashMap;

use archkeel_facts::envelope::{Facts, Target};
use archkeel_facts::profile_traits::AnalysisCapabilities;
use archkeel_facts::{FactData, Section};
use archkeel_store::Ingested;

use crate::constructs::Constructs;
use crate::coverage::{self, Incomplete};
use crate::cycles::{self, Cycle};
use crate::door_reach::{self, TrojanHorses};
use crate::edges::{self, Edge, Level};
use crate::gap_class::{self, Class};
use crate::ids::{id_of, Id, ModuleId, PackageId, Table};
use crate::imports::{self, FixedRuntimeLoad, Import};
use crate::modules::{self, Module, Package};
use crate::needs::Needs;
use crate::observed::{self, Observed};
use crate::reason::Reason;
use crate::settings::{Producer, Settings};
use crate::topology::{self, Measure};

mod written;

pub(crate) use written::DoorInventory;

/// The reply part of the model of one run.
#[derive(Debug)]
pub struct Graph {
    modules: Table<ModuleId, Module>,
    packages: Table<PackageId, Package>,
    incomplete: Option<Incomplete>,
    gaps: Vec<crate::gaps::CoverageGap>,
    windows: std::collections::BTreeMap<String, crate::gaps::Window>,
    settings: Settings,
    imports: Vec<Import>,
    fixed_runtime_loads: Vec<FixedRuntimeLoad>,
    /// The names that the records of the reply bind or declare (AD-668, AD-1048).
    names: crate::imports::Names,
    /// The source and target module of each resolved macro body (AD-670).
    macro_bodies: Vec<(String, String)>,
    /// The public module-level items, when a rule of the run reads them (AD-670).
    published: Option<Vec<crate::published_items::PublicItem>>,
    module_edges: Vec<Edge>,
    package_edges: Vec<Edge>,
    module_measures: Vec<Measure>,
    package_measures: Vec<Measure>,
    symbol_counts: Option<Vec<usize>>,
    cycles: Vec<Cycle>,
    observed: Observed,
    builtins: Vec<String>,
    constructs: Constructs,
    /// The symbol table, when a need of the run reads it (AD-512).
    symbols: Option<crate::symbols::Symbols>,
    written_doors: Option<DoorInventory>,
    configuration_imports: Option<Vec<std::ops::Range<usize>>>,
    /// The declared reach of the trojan horse sites (AD-664).
    trojan_horses: TrojanHorses,
    unresolved_imports: Vec<imports::UnresolvedImport>,
}

impl Graph {
    /// Derive the reply part of a model from a validated reply and the settings of the shell.
    pub fn derive(reply: &Ingested, settings: Settings) -> Result<Graph, Reason> {
        Self::derive_for(reply, settings, &Needs::default())
    }

    /// Derive the reply part for a run with `needs`: a need that reads the symbols adds the
    /// symbol table (AD-512), when the collector of the profile states symbol facts. Without a need,
    /// the reply part is the same as `derive` gives.
    pub fn derive_for(
        reply: &Ingested,
        settings: Settings,
        needs: &Needs,
    ) -> Result<Graph, Reason> {
        let facts = admitted(reply, &settings)?;
        let mut graph = Self::from_facts(facts, reply.analysis_capabilities(), settings, needs)?;
        if needs.symbols() && graph.observed.analysis.symbol_facts {
            graph.symbols = Some(crate::symbol_table::derive(
                facts,
                &graph.modules,
                graph.observed.analysis.symbol_sites,
            ));
        }
        if needs.published() {
            graph.published = Some(crate::published_items::items(facts));
        }
        Ok(graph)
    }

    pub(crate) fn from_facts(
        facts: &Facts,
        analysis: AnalysisCapabilities,
        settings: Settings,
        needs: &Needs,
    ) -> Result<Graph, Reason> {
        let settings = settings.bound(&facts.adapter.name, facts.profile.as_str());
        let (modules, packages) = modules::tables(&facts.files)?;
        // AD-664: the declared reach of the trojan horses; a declared gap names no unresolved import.
        let mut trojan_horses = door_reach::matched(needs.trojan_horses(), facts, &settings);
        let mut split = imports::split(facts, analysis.target_marks, |gap| {
            trojan_horses.of_gap(gap).is_some()
        });
        let written_doors = if settings.producer() == Producer::Trusted {
            facts.written_sites.as_ref().map(DoorInventory::read)
        } else {
            None
        };
        let configuration_imports: Option<Vec<std::ops::Range<usize>>> =
            if settings.producer() == Producer::Trusted && analysis.written_sites_required {
                let mut start = 0;
                Some(
                    written_doors
                        .iter()
                        .flat_map(DoorInventory::configuration_lengths)
                        .map(|length| {
                            let range = start..start + length;
                            start += length;
                            range
                        })
                        .collect(),
                )
            } else {
                None
            };
        if configuration_imports.is_some() {
            split.unknown.clear();
            split.names = imports::Names::default();
            split.macro_bodies.clear();
            let packages: HashMap<&str, &str> = facts
                .files
                .iter()
                .map(|file| (file.module.as_str(), file.package.as_str()))
                .collect();
            split.imports = written_doors
                .iter()
                .flat_map(DoorInventory::door_imports)
                .cloned()
                .map(|mut import| {
                    if let Some(package) = packages.get(import.source_module()) {
                        import.source_package = (*package).to_owned();
                    }
                    if let Some(package) = packages.get(import.target_module()) {
                        import.target_package = (*package).to_owned();
                    }
                    import
                })
                .collect();
        }
        split.imports.extend(trojan_horses.take_imports());
        split.names.declared = crate::published_items::declared(facts);
        let (module_edges, package_edges) =
            edges::both(&facts.files, &split.imports, settings.namespace());
        let module_measured = topology::modules(&modules, &module_edges, &split.macro_bodies);
        let package_measured = topology::packages(&packages, &package_edges);
        let mut cycles = cycles::cycles(
            &modules,
            &packages,
            (&module_measured, &module_edges),
            (&package_measured, &package_edges),
        );
        if let Some(configurations) = &configuration_imports {
            cycles.clear();
            for range in configurations {
                let imports = &split.imports[range.clone()];
                let (module_edges, package_edges) =
                    edges::both(&facts.files, imports, settings.namespace());
                let module_measured = topology::modules(&modules, &module_edges, &[]);
                let package_measured = topology::packages(&packages, &package_edges);
                cycles.extend(cycles::cycles(
                    &modules,
                    &packages,
                    (&module_measured, &module_edges),
                    (&package_measured, &package_edges),
                ));
            }
            cycles.sort_by(|a, b| a.id().cmp(b.id()));
            cycles.dedup_by(|a, b| a.id() == b.id());
        }
        // AD-564: each gap has one class; the state, the gap rows and the scope facts read it.
        let names: std::collections::HashSet<&str> =
            modules.iter().map(|(_, module)| module.name()).collect();
        let classes = gap_class::classes(&facts.coverage, |name| names.contains(name));
        let whole = classes.iter().filter(|c| **c == Class::Whole).count();
        let live_target = match settings.producer() {
            Producer::Trusted if facts.profile_limits.is_some() => facts.runtime.target_source,
            Producer::Trusted | Producer::External => None,
        };
        let mut observed = observed::observed(facts, analysis, &classes, live_target);
        let windows = if settings.door_rules() {
            crate::gaps::windows(facts, &classes, |name| names.contains(name), needs)
        } else {
            std::collections::BTreeMap::new()
        };
        observed.effect_gaps = door_reach::narrowed(&trojan_horses, observed.effect_gaps, |id| {
            windows.contains_key(id)
        });
        let gaps = crate::gaps::coverage_gaps(&facts.coverage, &classes);
        drop(names);
        let constructs = Constructs::derive(facts, settings.producer() == Producer::Trusted)?;
        Ok(Graph {
            symbol_counts: symbol_counts(facts, &modules),
            modules,
            packages,
            incomplete: coverage::incomplete(&facts.coverage, whole, split.unknown.len()),
            gaps,
            windows,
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
            builtins: builtins(facts),
            constructs,
            symbols: None,
            written_doors,
            configuration_imports,
            trojan_horses,
            unresolved_imports: split.unknown,
        })
    }

    /// The declared reach of the trojan horse sites, matched to the trojan horses of the reply (AD-664).
    pub fn trojan_horses(&self) -> &TrojanHorses {
        &self.trojan_horses
    }

    pub(crate) fn written_doors(&self) -> Option<&DoorInventory> {
        self.written_doors.as_ref()
    }

    /// Written entries whose compiler bindings are unique in their configuration.
    pub fn written_named_uses(
        &self,
    ) -> impl Iterator<Item = (&Import, &archkeel_facts::door::Binding, Option<&str>, bool)> {
        self.written_doors.iter().flat_map(|d| d.named_uses())
    }

    /// The modules of the reply, in the order of the reply.
    pub fn modules(&self) -> &Table<ModuleId, Module> {
        &self.modules
    }

    /// The module IDs and rows, in the order of the reply.
    pub fn module_rows(&self) -> impl Iterator<Item = (ModuleId, &Module)> {
        // A nested opaque iterator can re-enter the compiler facts hook while it holds its lock.
        self.modules
            .rows()
            .iter()
            .enumerate()
            .map(|(index, module)| (id_of(index), module))
    }

    /// The recorded module with this ID.
    pub fn module(&self, id: ModuleId) -> Option<&Module> {
        self.modules.get(id)
    }

    /// The packages of the reply, in name order.
    pub fn packages(&self) -> &Table<PackageId, Package> {
        &self.packages
    }

    /// The package names of the reply, in name order.
    pub fn package_names(&self) -> impl Iterator<Item = &str> {
        self.packages.rows().iter().map(Package::name)
    }

    /// The package name, record ID, member record IDs, and (fan-in, fan-out, rank), in name order.
    pub fn package_rows(
        &self,
    ) -> impl Iterator<Item = (&str, &str, Vec<&str>, (usize, usize, usize))> {
        let packages = self.packages.rows();
        packages.iter().enumerate().map(|(index, package)| {
            let members = package
                .modules()
                .iter()
                .filter_map(|&id| self.module(id))
                .map(Module::fact_id)
                .collect();
            let measure = self.package_measure(id_of(index));
            (package.name(), package.fact_id(), members, measure)
        })
    }

    /// The name of the recorded package of this module.
    pub fn module_package_name(&self, id: ModuleId) -> Option<&str> {
        let module = self.modules.get(id)?;
        self.packages.get(module.package()).map(Package::name)
    }

    /// What the reply proves not seen, if anything. It can only give UNKNOWN, never PASS.
    pub fn incomplete(&self) -> Option<Incomplete> {
        self.incomplete
    }

    /// True when the only thing that the reply proves not seen is a set of unresolved imports that
    /// no gap names: an unknown edge, and no unknown file (AD-1560).
    pub fn only_unknown_imports(&self) -> bool {
        matches!(self.incomplete, Some(Incomplete::UnknownImports(_)))
    }

    /// Referencing sites for the unresolved imports that no coverage gap names.
    pub fn unresolved_imports(&self) -> &[imports::UnresolvedImport] {
        &self.unresolved_imports
    }

    /// The coverage gaps of the reply, in its order (AD-484).
    pub fn coverage_gaps(&self) -> &[crate::gaps::CoverageGap] {
        &self.gaps
    }

    /// The windows of this linked scan, by gap ID.
    pub fn windows(&self) -> &std::collections::BTreeMap<String, crate::gaps::Window> {
        &self.windows
    }

    /// The settings of the shell: the namespace and the standard library of the profile.
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// The resolved imports that are not macro bodies, in the order of the reply.
    pub fn imports(&self) -> &[Import] {
        &self.imports
    }

    /// Import indexes in each independently compiled configuration.
    pub fn configuration_imports(&self) -> Option<&[std::ops::Range<usize>]> {
        self.configuration_imports.as_deref()
    }

    /// Fixed targets from the linked collector, before dependency resolution or declarations.
    pub fn fixed_runtime_loads(&self) -> &[FixedRuntimeLoad] {
        &self.fixed_runtime_loads
    }

    pub(crate) fn imports_for_symbol_rule(
        &self,
        source_names_only: bool,
    ) -> impl Iterator<Item = &Import> {
        // A saved reply does not distinguish a written name from an inferred receiver.
        let live = self.settings.producer() == Producer::Trusted;
        self.imports
            .iter()
            .filter(move |import| !source_names_only || live && import.written_name())
    }

    /// The source and target module of each resolved macro body (AD-670).
    pub(crate) fn macro_bodies(&self) -> &[(String, String)] {
        &self.macro_bodies
    }

    /// The public module-level items, when a rule of the run reads them (AD-670).
    pub(crate) fn published(&self) -> Option<&[crate::published_items::PublicItem]> {
        self.published.as_deref()
    }

    /// Whether a record binds `symbol` under another name (`use a::Profile as Lang`, AD-668).
    pub(crate) fn renamed(&self, symbol: &str) -> bool {
        self.names.renamed(symbol)
    }

    /// Whether a module-level symbol of this name lies in a module that `of_target` accepts
    /// (AD-1048).
    pub(crate) fn declared(&self, of_target: impl Fn(&str) -> bool, symbol: &str) -> bool {
        self.names.declared(of_target, symbol)
    }

    /// The edges of one level, in the order of their (source, target) pairs.
    pub fn edges(&self, level: Level) -> &[Edge] {
        match level {
            Level::Module => &self.module_edges,
            Level::Package => &self.package_edges,
        }
    }

    /// The fan-in, fan-out and rank of a module. The fan counts include macro body pairs.
    pub fn module_measure(&self, module: ModuleId) -> (usize, usize, usize) {
        topology::of(&self.module_measures, module)
    }

    /// The fan-in, fan-out and rank of a package.
    pub fn package_measure(&self, package: PackageId) -> (usize, usize, usize) {
        topology::of(&self.package_measures, package)
    }

    /// The number of symbols of a module, or `None` when the reply has no symbols section.
    pub fn symbol_count(&self, module: ModuleId) -> Option<usize> {
        let counts = self.symbol_counts.as_ref()?;
        Some(counts.get(module.index()).copied().unwrap_or(0))
    }

    /// The module and package cycles, sorted by id.
    pub fn cycles(&self) -> &[Cycle] {
        &self.cycles
    }

    /// The original construct inventory and actual named owners of the reply.
    pub(crate) fn constructs(&self) -> &Constructs {
        &self.constructs
    }

    /// The symbol table, when a need of the run reads it (AD-512).

    pub(crate) fn symbols(&self) -> Option<&crate::symbols::Symbols> {
        self.symbols.as_ref()
    }

    /// The language name of the collector that read the modules, as the collector states it
    /// (AD-494). The model compares no name and maps none.
    pub fn language(&self) -> &'static str {
        self.observed.analysis.language
    }

    /// What the reply says about its own scope (slice S4).
    pub(crate) fn observed(&self) -> &Observed {
        &self.observed
    }

    /// The names of the builtin import targets of the reply.
    pub(crate) fn builtins(&self) -> &[String] {
        &self.builtins
    }
}

/// The names of the builtin import targets (`BuiltinTarget.name`).
fn builtins(facts: &Facts) -> Vec<String> {
    facts
        .imports
        .iter()
        .filter_map(|target| match target {
            Target::Builtin { name, .. } => Some(name.clone()),
            _ => None,
        })
        .collect()
}

/// The symbols of each module, when the reply has a symbols section (`symbols_measured`).
fn symbol_counts(facts: &Facts, modules: &Table<ModuleId, Module>) -> Option<Vec<usize>> {
    let records = facts.sections.iter().find_map(|section| match section {
        Section::Symbols(records) => Some(records),
        _ => None,
    })?;
    let mut by_name: HashMap<&str, usize> = HashMap::new();
    for record in records {
        if let Some(Some(module)) = record.data.fields().module {
            *by_name.entry(module).or_default() += 1;
        }
    }
    Some(
        modules
            .iter()
            .map(|(_, module)| by_name.get(module.name()).copied().unwrap_or(0))
            .collect(),
    )
}

/// The facts of the reply, when the settings of the shell hold for it (AD-372, AD-1116).
fn admitted<'a>(reply: &'a Ingested, settings: &Settings) -> Result<&'a Facts, Reason> {
    let facts = &reply.reply().facts;
    let pinned = archkeel_store::standard_library(&facts.validation.standard_library);
    settings
        .check(facts.profile.as_str(), &pinned)
        .map_err(Reason::Refused)?;
    settings
        .bind_roots(&facts.source.scope)
        .map_err(Reason::Refused)?;
    crate::settings::check_reach(facts).map_err(Reason::Refused)?;
    for file in &facts.files {
        settings
            .admits(file.module.as_str(), file.package.as_str())
            .map_err(Reason::Refused)?;
    }
    Ok(facts)
}
