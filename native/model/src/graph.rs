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

use archkeel_facts::envelope::Facts;
use archkeel_facts::profile_traits::AnalysisCapabilities;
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
use crate::ownership::in_scope;
use crate::reason::Reason;
use crate::settings::{Producer, Settings};
use crate::topology::{self, Measure};

pub(crate) mod join;
mod written;

pub use written::DoorInventory;

/// An authority that exists only for the part that produced it: a joined graph does not have it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Authority {
    /// The typed statements of the profile of the linked collector, unless every part states the same ones.
    ProfileLimits,
    /// The compiler's written-site inventory, for a profile that requires it.
    WrittenDoors,
    /// The public module-level items of a part.
    PublicItems,
    /// The construct inventory of a part.
    ConstructEvidence,
    /// The declared trojan horse reach of a part, when a part declared some.
    TrojanHorseReach,
}

impl Authority {
    /// The hold text of a rule that needs this authority from a joined graph.
    pub fn hold(self) -> &'static str {
        match self {
            Authority::ProfileLimits => {
                "authority exists only per part, not joined: profile limits"
            }
            Authority::WrittenDoors => "authority exists only per part, not joined: written doors",
            Authority::PublicItems => "authority exists only per part, not joined: public items",
            Authority::TrojanHorseReach => {
                "authority exists only per part, not joined: declared trojan horse reach"
            }
            Authority::ConstructEvidence => {
                "authority exists only per part, not joined: construct evidence"
            }
        }
    }
}

/// The reply part of the model of one run.
#[derive(Debug)]
pub struct Graph {
    modules: Table<ModuleId, Module>,
    packages: Table<PackageId, Package>,
    incomplete: Vec<Incomplete>,
    gaps: Vec<crate::gaps::CoverageGap>,
    windows: std::collections::BTreeMap<String, crate::gaps::Window>,
    linked: bool,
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
    /// True for the join of the graphs of several parts (`Graph::join`): an authority that exists only for the part
    /// that produced it is absent.
    joined: bool,
    /// True when a part of the join had declared trojan horse reach: the join keeps the narrowed effects of each part,
    /// but not the declarations that justify them.
    lost_reach: bool,
    /// For a system of several profiles: the graph of each profile, joined within the profile. The evidence that
    /// belongs to a profile (capabilities, limits, constructs, doors) is read there, never from this union, which
    /// holds only the topology. Empty for a graph of one profile.
    profile_graphs: Vec<Graph>,
    /// The profile of each module of a system of several profiles.
    module_profiles: std::collections::BTreeMap<String, String>,
}

impl Graph {
    /// Derive the reply part of a model from a validated reply and the settings of the shell.
    pub fn derive(reply: &Ingested, settings: Settings) -> Result<Graph, Reason> {
        Self::derive_for(reply, settings, &Needs::default(), TrojanHorses::default())
    }

    /// Derive the reply part for a run with `needs`: a need that reads the symbols adds the
    /// symbol table (AD-512), when the collector of the profile states symbol facts. Without a need,
    /// the reply part is the same as `derive` gives.
    pub fn derive_for(
        reply: &Ingested,
        settings: Settings,
        needs: &Needs,
        reach: TrojanHorses,
    ) -> Result<Graph, Reason> {
        let facts = admitted(reply, &settings)?;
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
            graph.published = Some(crate::published_items::items(facts));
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
        let settings = settings.bound(&facts.adapter.name, facts.profile.as_str());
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
        let cycles = if let Some(configurations) = &configuration_imports {
            cycles::compiled(
                &modules,
                &packages,
                &facts.files,
                &settings,
                configurations
                    .iter()
                    .map(|range| &split.imports[range.clone()]),
            )
        } else {
            cycles::cycles(
                &modules,
                &packages,
                (&module_measured, &module_edges),
                (&package_measured, &package_edges),
            )
        };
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
        crate::pair_gaps::measure_module_cycles(&mut observed.pair_gaps, &names, &split.imports);
        let windows = if settings.door_rules() {
            crate::gaps::windows(facts, &classes, |name| names.contains(name))
        } else {
            std::collections::BTreeMap::new()
        };
        observed.effect_gaps = door_reach::narrowed(&trojan_horses, observed.effect_gaps, |id| {
            windows.contains_key(id)
        });
        let gaps = crate::gaps::coverage_gaps(&facts.coverage, &classes);
        drop(names);
        let constructs = Constructs::derive(facts);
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
            written_doors,
            configuration_imports,
            trojan_horses,
            unresolved_imports: split.unknown,
            joined: false,
            lost_reach: false,
            profile_graphs: Vec::new(),
            module_profiles: std::collections::BTreeMap::new(),
        })
    }

    /// True for a system of several profiles (the Rust, Python and TypeScript parts of one tree).
    pub fn is_mixed(&self) -> bool {
        !self.profile_graphs.is_empty()
    }

    /// The profiles of the graph: one for a graph of one profile.
    pub fn profile_names(&self) -> Vec<&str> {
        if self.profile_graphs.is_empty() {
            vec![self.settings.profile_name()]
        } else {
            self.profile_graphs
                .iter()
                .map(|graph| graph.settings.profile_name())
                .collect()
        }
    }

    /// The graph that holds the evidence of `profile`: this graph when it has one profile.
    pub fn profile_graph(&self, profile: &str) -> Option<&Graph> {
        if self.profile_graphs.is_empty() {
            return (self.settings.profile_name() == profile).then_some(self);
        }
        self.profile_graphs
            .iter()
            .find(|graph| graph.settings.profile_name() == profile)
    }

    /// The profile of a module of the graph.
    pub fn profile_of(&self, module: &str) -> Option<&str> {
        if self.profile_graphs.is_empty() {
            return self
                .modules
                .iter()
                .any(|(_, row)| row.name() == module)
                .then(|| self.settings.profile_name());
        }
        self.module_profiles.get(module).map(String::as_str)
    }

    /// The graph that holds the evidence of the profile of `module`: this graph when it has one profile, `None` for a
    /// module of no profile of a system of several.
    pub fn evidence_of(&self, module: &str) -> Option<&Graph> {
        if self.profile_graphs.is_empty() {
            return Some(self);
        }
        self.profile_graph(self.module_profiles.get(module)?)
    }

    /// The capabilities of the profile of `module`; the conjunction is not defined across profiles, so a module of no
    /// profile has none.
    pub fn analysis_of(&self, module: &str) -> Option<&AnalysisCapabilities> {
        self.evidence_of(module)
            .map(|graph| graph.observed.analysis())
    }

    /// The graph of each profile: this graph when it has one profile.
    pub fn evidence_all(&self) -> Vec<&Graph> {
        if self.profile_graphs.is_empty() {
            vec![self]
        } else {
            self.profile_graphs.iter().collect()
        }
    }

    /// The graphs of the profiles of the modules under `prefix`: a rule over a source reads these profiles and no
    /// other. A prefix that holds no module reads every profile, since nothing says which profile it would hold.
    pub fn evidence_under(&self, prefix: &str) -> Vec<&Graph> {
        if self.profile_graphs.is_empty() {
            return vec![self];
        }
        let mut found: Vec<&Graph> = Vec::new();
        let graphs = self
            .module_profiles
            .iter()
            .filter(|(module, _)| in_scope(module, prefix))
            .filter_map(|(_, profile)| self.profile_graph(profile));
        for graph in graphs {
            if found.iter().all(|known| !std::ptr::eq(*known, graph)) {
                found.push(graph);
            }
        }
        if found.is_empty() {
            self.evidence_all()
        } else {
            found
        }
    }

    /// The construct inventory that a rule over the modules under `prefix` reads: the inventory of the one profile of
    /// those modules, or the union of the profiles when they are several. Its flags and capabilities are the
    /// stricter of those profiles, so a profile that the rule does not range over holds nothing back.
    pub fn constructs_under(&self, prefix: &str) -> std::borrow::Cow<'_, Constructs> {
        let evidence = self.evidence_under(prefix);
        match evidence.as_slice() {
            [one] => std::borrow::Cow::Borrowed(&one.constructs),
            many => std::borrow::Cow::Owned(Constructs::joined(
                many.iter().map(|graph| graph.constructs.clone()).collect(),
            )),
        }
    }

    /// True when `holds` is true of the graph of EVERY profile (a capability that the rule needs from all of them).
    pub fn every_profile(&self, holds: impl Fn(&Graph) -> bool) -> bool {
        if self.profile_graphs.is_empty() {
            return holds(self);
        }
        self.profile_graphs.iter().all(holds)
    }

    /// True when `holds` is true of the graph of ANY profile (a requirement that one profile makes).
    pub fn any_profile(&self, holds: impl Fn(&Graph) -> bool) -> bool {
        if self.profile_graphs.is_empty() {
            return holds(self);
        }
        self.profile_graphs.iter().any(holds)
    }

    /// True for the join of several parts: each authority of `Authority` that a part held on its own is then absent.
    pub fn is_joined(&self) -> bool {
        self.joined
    }

    /// True when a joined graph lacks the authority that a rule of its kind needs. A graph of one part never does:
    /// its absences are the ordinary ones of its reply.
    pub fn authority_lost(&self, authority: Authority) -> bool {
        if !self.profile_graphs.is_empty() {
            // A system of several profiles: the authority of a profile is lost only when that profile joined
            // several parts; a profile of one part keeps its own.
            return self
                .profile_graphs
                .iter()
                .any(|graph| graph.authority_lost(authority));
        }
        self.joined
            && match authority {
                Authority::ProfileLimits => self.observed.profile_limits.is_none(),
                Authority::WrittenDoors => self.observed.analysis.written_sites_required,
                Authority::TrojanHorseReach => self.lost_reach,
                Authority::PublicItems => self.published.is_none(),
                Authority::ConstructEvidence => !self.constructs.constructs_measured,
            }
    }

    /// The declared reach of the trojan horse sites, matched to the trojan horses of the reply (AD-664).
    pub fn trojan_horses(&self) -> &TrojanHorses {
        &self.trojan_horses
    }

    /// The compiler's written sites and their bound imports, when supplied.
    pub fn written_doors(&self) -> Option<&DoorInventory> {
        self.written_doors.as_ref()
    }

    /// Written entries with a unique binding in their compiler configuration.
    pub fn written_named_uses(
        &self,
    ) -> impl Iterator<Item = (&Import, &archkeel_facts::door::Binding, Option<&str>, bool)> {
        self.written_door_sets().flat_map(DoorInventory::named_uses)
    }

    /// The compiler's written-site inventory of each profile that has one: a profile of one part keeps its own.
    pub fn written_door_sets(&self) -> impl Iterator<Item = &DoorInventory> {
        self.evidence_all()
            .into_iter()
            .filter_map(|graph| graph.written_doors.as_ref())
    }

    pub(crate) fn import_sets(&self) -> impl Iterator<Item = (usize, &[Import])> {
        self.configuration_imports
            .iter()
            .flatten()
            .map(|range| (range.start, &self.imports[range.clone()]))
            .chain(
                self.configuration_imports
                    .is_none()
                    .then_some((0, self.imports.as_slice())),
            )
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

    /// What the reply proves not seen. This evidence can hold coverage, never establish it.
    pub fn incomplete(&self) -> &[Incomplete] {
        &self.incomplete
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

    /// Walk reverse re-export edges from a module. A cycle visits each module once.
    pub fn reexport_facades<'a>(
        module: &'a str,
        reexports: &[(&'a str, &'a str)],
    ) -> impl Iterator<Item = &'a str> {
        let mut reached = vec![module];
        let mut next = 0;
        while let Some(&target) = reached.get(next) {
            next += 1;
            add_reexport_facades(target, reexports, &mut reached);
        }
        reached.into_iter().skip(1)
    }

    /// Fixed targets from the linked collector, before dependency resolution or declarations.
    pub fn fixed_runtime_loads(&self) -> &[FixedRuntimeLoad] {
        &self.fixed_runtime_loads
    }

    /// The source and target module of each resolved macro body (AD-670).
    pub fn macro_bodies(&self) -> &[(String, String)] {
        &self.macro_bodies
    }

    /// The public module-level items, when a rule of the run reads them (AD-670).
    pub fn published(&self) -> Option<&[crate::published_items::PublicItem]> {
        self.published.as_deref()
    }

    /// Whether a record binds `symbol` under another name (`use a::Profile as Lang`, AD-668).
    pub fn renamed(&self, symbol: &str) -> bool {
        self.names.renamed(symbol)
    }

    /// Whether a module-level symbol of this name lies in a module that `of_target` accepts
    /// (AD-1048).
    pub fn declared(&self, of_target: impl Fn(&str) -> bool, symbol: &str) -> bool {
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

    /// Construct observations and producer coverage before rule selection.
    pub fn constructs(&self) -> &Constructs {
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

    /// True only when the store validated the output of a linked evidence producer.
    pub fn linked(&self) -> bool {
        self.linked
    }

    /// What the reply says about its own scope (slice S4).
    pub fn observed(&self) -> &Observed {
        &self.observed
    }

    /// Symbol names and their physical modules.
    pub fn construct_symbols(&self) -> &[(String, String)] {
        self.constructs.symbols()
    }

    /// The names of the builtin import targets of the reply.
    pub fn builtins(&self) -> &[String] {
        &self.builtins
    }
}

fn import_inputs(
    facts: &Facts,
    analysis: AnalysisCapabilities,
    doors: Option<&DoorInventory>,
    trojan_horses: &mut TrojanHorses,
) -> (imports::Split, Option<Vec<std::ops::Range<usize>>>) {
    let (mut split, ranges) = if analysis.written_sites_required {
        let mut split = imports::Split::default();
        let ranges = doors
            .map(|doors| doors.project(&facts.files, &mut split.imports))
            .unwrap_or_default();
        (split, Some(ranges))
    } else {
        let mut split = imports::split(facts, analysis.target_marks, |gap| {
            trojan_horses.of_gap(gap).is_some()
        });
        split.imports.extend(trojan_horses.take_imports());
        (split, None)
    };
    split.names.declared = crate::published_items::declared(facts);
    (split, ranges)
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
    for file in &facts.files {
        settings
            .admits(file.module.as_str(), file.package.as_str())
            .map_err(Reason::Refused)?;
    }
    Ok(facts)
}

fn add_reexport_facades<'a>(
    target: &str,
    reexports: &[(&'a str, &'a str)],
    reached: &mut Vec<&'a str>,
) {
    for (facade, _) in reexports.iter().filter(|(_, to)| *to == target) {
        if !reached.contains(facade) {
            reached.push(facade);
        }
    }
}
