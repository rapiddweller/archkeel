// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The model of one run: what the contract and the reply give, derived once.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use archkeel_contract::{Component, Contract, Rule};
use archkeel_facts::envelope::{ExcludedSource, Facts, Target};

use crate::gaps::{CoverageGap, Window, WindowComponent, WindowOrigin};
use crate::graph::Graph;
use crate::ids::{ComponentId, ModuleId, Table};
use crate::imports::{Import, OwnedImport, Resolved};
use crate::ownership;
use crate::page_boundary::PageBoundary;
use crate::pair_gaps::{self, PairGap};
use crate::reason::{Reason, Unsupported};
use crate::settings::Producer;

/// Observed local imports between two owned components, before publication limits.
pub struct ComponentRelationship<'a> {
    /// The source component ID.
    pub source: &'a str,
    /// The target component ID.
    pub target: &'a str,
    /// The original imports, including all configuration evidence.
    pub imports: Vec<&'a Import>,
}

impl ComponentRelationship<'_> {
    /// The number of distinct import or written-site IDs.
    pub fn count(&self) -> usize {
        self.imports
            .iter()
            .map(|import| import.id())
            .collect::<std::collections::BTreeSet<_>>()
            .len()
    }
}

/// The model of one contract of a run: the contract, the reply part (`Graph`), the components,
/// the owner of each module and the state of the scope (made one time, slice S4).
#[derive(Debug)]
pub struct Model {
    contract: Contract,
    defaults: Vec<Rule>,
    components: Table<ComponentId, Component>,
    owners: HashMap<ModuleId, ComponentId>,
    module_owners: HashMap<String, ComponentId>,
    graph: Arc<Graph>,
    pairs: Vec<PairGap>,
    pub(crate) page_boundary: PageBoundary,
    serial: u64,
}

/// The serial of the next model: a PASS decision names the model that made it (AD-378).
static SERIALS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// The one component of `model` that claims a module name, or `None` when zero or many claim it.
pub fn owner_of(model: &Model, module: &str) -> Option<ComponentId> {
    model.owner_of_name(module)
}

impl Model {
    /// O(1) ownership lookup by module name from prebuilt component index.
    pub(crate) fn owner_of_name(&self, module: &str) -> Option<ComponentId> {
        self.module_owners.get(module).copied()
    }

    /// Observed imports between uniquely owned components, in the selected source domain.
    pub fn observed_crossings<'m>(&'m self) -> impl Iterator<Item = OwnedImport<'m>> {
        self.graph().imports().iter().filter_map(move |import| {
            let (from, to) = (
                self.owner_of_name(import.source_module())?,
                self.owner_of_name(import.target_module())?,
            );
            (from != to).then_some(OwnedImport {
                import,
                source: self.components().get(from)?,
                target: self.components().get(to)?,
            })
        })
    }
    /// The components of a contract, in contract order.
    pub(crate) fn components_of(
        contract: &Contract,
    ) -> Result<Table<ComponentId, Component>, Reason> {
        Table::of_rows(contract.components().to_vec()).ok_or(Reason::TooManyRows("components"))
    }

    /// The model of a marker-6 directory contract (`ContractTree::comparison`): a component with a
    /// directory and no claim owns the modules below its directory (slice S5a, O4: crate level).
    pub fn of_directories(
        contract: &Contract,
        graph: Graph,
        static_serving: Option<&str>,
    ) -> Result<Model, Box<(Graph, Reason)>> {
        let components = match Model::components_of(contract) {
            Ok(components) => {
                match ownership::with_directory_claims(
                    components,
                    graph.modules().iter().map(|(_, row)| row),
                ) {
                    Ok(claimed) => claimed,
                    Err(_) => {
                        let reason = Reason::Unsupported(Unsupported::Hygiene(
                            "ownership: two components claim the same path",
                        ));
                        return Err(Box::new((graph, reason)));
                    }
                }
            }
            Err(reason) => return Err(Box::new((graph, reason))),
        };
        Ok(Model::made(
            contract.clone(),
            components,
            Arc::new(graph),
            static_serving,
        ))
    }

    /// The model of one contract over a reply part.
    pub(crate) fn made(
        contract: Contract,
        components: Table<ComponentId, Component>,
        graph: Arc<Graph>,
        static_serving: Option<&str>,
    ) -> Model {
        let modules = graph.modules();
        let module_owners = ownership::owners_by_name(&components);
        let owners = ownership::owners(&module_owners, modules.iter());
        // Eval reads the pairs in each rule's scope, even when the tree keeps them for run coverage.
        let pairs = pair_gaps::pairs(&components, &graph);
        let page_boundary = PageBoundary::read(&graph, static_serving);
        let mode = *contract.contract_mode();
        let defaults = graph
            .evidence_all()
            .into_iter()
            .filter(|part| part.observed().analysis().construct_defaults)
            .flat_map(|part| {
                let profile = part.settings().profile_name();
                part.construct_scopes()
                    .into_iter()
                    .flat_map(move |source| Rule::construct_defaults(source, profile, mode))
            })
            .chain(contract.default_conformity())
            .collect();
        Model {
            defaults,
            contract,
            components,
            owners,
            module_owners,
            graph,
            pairs,
            page_boundary,
            serial: SERIALS.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        }
    }

    /// The serial of this model, distinct for each model of the process.
    ///
    /// A caller can read the model serial, but cannot change it (E0616).
    ///
    /// ```
    /// fn serial(model: &archkeel_model::Model) -> u64 { model.serial() }
    /// ```
    ///
    /// ```compile_fail,E0616
    /// use archkeel_model::Model;
    /// fn forge(mut previous: Model) -> Model {
    ///     previous.serial = 1;
    ///     previous
    /// }
    /// ```
    pub fn serial(&self) -> u64 {
        self.serial
    }

    /// The contract of the model.
    pub fn contract(&self) -> &Contract {
        &self.contract
    }

    /// Profile defaults before Eval matches the contract's declared checks.
    pub fn default_rules(&self) -> &[Rule] {
        &self.defaults
    }

    /// The assigned pair gaps of the run.
    pub fn pairs(&self) -> &[PairGap] {
        &self.pairs
    }

    /// Whether the compiler reports a complete written inventory.
    pub fn has_written_coverage(&self) -> bool {
        self.graph
            .written_doors()
            .is_some_and(|doors| doors.complete() && doors.unavailable().is_none())
    }

    /// The reply part of the model.
    pub fn graph(&self) -> &Graph {
        &self.graph
    }

    /// The signatures that the contract declares.
    pub fn declared_signatures(&self) -> &[archkeel_contract::DeclaredSignature] {
        self.contract.signatures()
    }

    /// The data types that the contract declares.
    pub fn declared_types(&self) -> &[archkeel_contract::DeclaredTypeSpec] {
        self.contract.declared_types()
    }

    /// The constants that the contract declares.
    pub fn declared_constants(&self) -> &[archkeel_contract::DeclaredConstant] {
        self.contract.declared_constants()
    }

    /// Relate a declared data type or constant binding to its observed symbol entity in the reply.
    pub fn related_declaration(
        &self,
        binding: Option<&str>,
    ) -> crate::signature_relation::SignatureRelation<'_> {
        crate::signature_relation::declaration_in_graph(binding, &self.graph)
    }

    /// The symbol table owning `binding` (`module:Name` or module name), across single or mixed graphs.
    pub fn declaration_symbols(&self, binding: &str) -> Option<&crate::symbols::Symbols> {
        crate::signature_relation::declaration_symbols(&self.graph, binding)
    }

    /// The symbol table of one profile graph, or the reason that it is not usable (AD-512).
    pub fn profile_symbols<'a>(
        &self,
        graph: &'a Graph,
    ) -> Result<&'a crate::symbols::Symbols, String> {
        let analysis = graph.observed().analysis;
        if !analysis.symbol_facts {
            return Err(format!(
                "the {} collector states no symbol facts",
                analysis.language.as_str()
            ));
        }
        let Some(table) = graph.symbols() else {
            return Err("the run has no symbol table".to_owned());
        };
        match &table.broken {
            Some(why) => Err(format!("the symbol facts are not consistent: {why}")),
            None => Ok(table),
        }
    }

    /// The declared signatures related to the observed entities of the reply. The Model relates; it maps no type and
    /// compares nothing: Eval decides from the pairs.
    pub fn related_signatures<'a>(
        &'a self,
        declared: &'a [archkeel_contract::DeclaredSignature],
    ) -> Vec<crate::signature_relation::RelatedSignature<'a>> {
        crate::signature_relation::relate_in_graph(declared, &self.graph)
    }

    /// The window of this contract, including its page load boundary.
    pub fn window(&self, id: &str) -> Option<&Window> {
        self.page_boundary
            .windows
            .get(id)
            .or_else(|| self.graph().windows().get(id))
    }

    /// The page load gaps of this contract.
    pub fn page_load_gaps(&self) -> &[CoverageGap] {
        &self.page_boundary.gaps
    }

    /// The items that only another platform builds. They hold no rule (AD-2406).
    pub fn platform_coverage(&self) -> &[archkeel_facts::door::PlatformGap] {
        self.graph.platform_coverage()
    }

    /// The comparison inventory of compiler-observed indirect Rust calls.
    pub fn rust_indirect_calls(&self) -> Option<&archkeel_facts::indirect_calls::IndirectCalls> {
        if self.graph.settings().producer() != Producer::Trusted {
            return None;
        }
        self.graph.observed().rust_indirect_calls.as_ref()
    }

    /// The linked scan's physical line counts for this rule.
    pub fn file_size(&self, rule_id: &str) -> Option<&archkeel_facts::data::file_sizes::FileSizes> {
        self.graph.settings().file_sizes().get(rule_id)
    }

    /// The components of the contract, in contract order.
    pub(crate) fn components(&self) -> &Table<ComponentId, Component> {
        &self.components
    }

    /// The component entries `(id, component)` in contract order.
    pub fn component_entries(&self) -> impl Iterator<Item = (ComponentId, &Component)> {
        self.components.iter()
    }

    /// The component rows in contract order.
    pub fn component_rows(&self) -> impl Iterator<Item = &Component> {
        self.components.rows().iter()
    }

    /// The component with this ID in the model.
    pub fn component_by_id(&self, id: ComponentId) -> Option<&Component> {
        self.components.get(id)
    }

    /// The component of a label.
    pub fn component(&self, label: &str) -> Option<ComponentId> {
        self.components
            .iter()
            .find(|(_, component)| component.label().as_text() == label)
            .map(|(id, _)| id)
    }

    /// The one component that owns a module, or `None` when zero or many claim it.
    pub fn owner(&self, module: ModuleId) -> Option<ComponentId> {
        self.owners.get(&module).copied()
    }

    /// The unique assignments in this model, indexed by observed module name.
    pub fn module_owners(&self) -> HashMap<&str, ComponentId> {
        self.owners
            .iter()
            .filter_map(|(&module, &owner)| Some((self.graph.module(module)?.name(), owner)))
            .collect()
    }

    /// The unique observed module at the window's source, if the evidence names one.
    fn window_source(&self, window: &Window) -> Option<ModuleId> {
        let owner_file = match &window.origin {
            WindowOrigin::IndirectCall { site } => Some(site.owner_file.as_str()),
            _ => window.file.as_deref(),
        };
        let mut candidates =
            self.graph()
                .module_rows()
                .filter(|(_, module)| match &window.source_module {
                    Some(source) => module.name() == source,
                    None => owner_file == Some(module.file()),
                });
        let (Some((id, _)), None) = (candidates.next(), candidates.next()) else {
            return None;
        };
        Some(id)
    }

    /// Assign a window from its observed source and the model's unique ownership relation.
    pub fn window_component(&self, window: &Window) -> WindowComponent<'_> {
        let Some(id) = self.window_source(window) else {
            return WindowComponent::Unresolved;
        };
        let Some(module) = self.graph().module(id) else {
            return WindowComponent::Unresolved;
        };
        let Some(component) = self.owner(id).and_then(|owner| self.component_by_id(owner)) else {
            return WindowComponent::Unresolved;
        };
        WindowComponent::Assigned {
            component_id: component.id().as_text(),
            module_fact_id: module.fact_id(),
            evidence: module.evidence(),
        }
    }

    /// The modules this model holds without a unique owner, in observation order.
    pub fn unassigned_modules(&self) -> impl Iterator<Item = (ModuleId, &crate::modules::Module)> {
        self.graph
            .module_rows()
            .filter(|(id, _)| self.owner(*id).is_none())
    }

    /// The assumption that the collector states for its proofs (AD-540), if it states one.
    pub fn scope_premise(&self) -> Option<&str> {
        self.graph().observed().scope_premise.as_deref()
    }

    /// What the producers could not state. Evidence for Report, never read by a verdict (AD-4421).
    pub fn limitations(&self) -> &[archkeel_facts::limitation::Limitation] {
        &self.graph().observed().limitations.items
    }

    /// True when every producer of the run records limitations: only then is an empty list a proof.
    pub fn limitations_recorded(&self) -> bool {
        self.graph().observed().limitations.recorded
    }

    /// The observed files excluded from the source scope.
    pub fn excluded_sources(&self) -> &[ExcludedSource] {
        &self.graph().observed().excluded_sources
    }

    /// Resolve an import's semantic target module for module-cycle analysis,
    /// omitting pure parent-to-child facade re-exports whose complete route proves containment.
    pub fn semantic_target<'a>(&self, import: &'a crate::imports::Import) -> Option<&'a str> {
        let is_facade = self
            .graph
            .analysis_of(import.source_module())
            .is_some_and(|analysis| analysis.static_facade_reexports);
        crate::edges::semantic_target(
            import,
            is_facade,
            crate::edges::ModulePackages::Rows(self.graph.modules()),
        )
    }

    /// Group observed local imports by the owners of their source and resolved target.
    pub fn observed_component_relationships<'a>(
        &'a self,
        facts: &[&Facts],
    ) -> Vec<ComponentRelationship<'a>> {
        let mut modules: Vec<_> = self.graph.module_rows().collect();
        modules.sort_by(|(_, a), (_, b)| (a.file(), a.name()).cmp(&(b.file(), b.name())));
        let mut owners = BTreeMap::new();
        for (id, module) in modules {
            if let Some(component) = self.owner(id).and_then(|owner| self.component_by_id(owner)) {
                owners.insert(module.name(), component.id().as_text());
            }
        }
        // The facts of every part: an import is judged by the facts of its own profile (AD-3432).
        let targets: HashMap<_, _> = facts
            .iter()
            .flat_map(|facts| facts.imports.iter())
            .map(|target| (target.import_id().as_str(), target))
            .collect();
        let mut pairs: BTreeMap<(&str, &str), Vec<&Import>> = BTreeMap::new();
        for import in self
            .graph
            .imports()
            .iter()
            .filter(|import| !import.declared())
        {
            let written = self
                .graph
                .analysis_of(import.source_module())
                .is_some_and(|analysis| analysis.written_sites_required);
            let target = if written {
                match import.resolved() {
                    Resolved::Local => import.target_module(),
                    Resolved::External(_) | Resolved::Builtin => continue,
                }
            } else {
                match targets.get(import.id()) {
                    Some(Target::Local { module, .. }) => module.as_str(),
                    _ => continue,
                }
            };
            if let (Some(&source), Some(&target)) =
                (owners.get(import.source_module()), owners.get(target))
            {
                pairs.entry((source, target)).or_default().push(import);
            }
        }
        pairs
            .into_iter()
            .map(|((source, target), imports)| ComponentRelationship {
                source,
                target,
                imports,
            })
            .collect()
    }

    /// Count observed imports for each component pair.
    pub fn observed_component_relationship_counts<'a>(
        &'a self,
        relationships: &[ComponentRelationship<'a>],
    ) -> BTreeMap<(&'a str, &'a str), usize> {
        let mut counts = BTreeMap::new();
        for relationship in relationships {
            if relationship.source != relationship.target {
                *counts
                    .entry((relationship.source, relationship.target))
                    .or_default() += relationship.count();
            }
        }
        counts
    }
}

#[cfg(test)]
#[path = "../tests/unit/model_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/unit/tree_tests.rs"]
mod relationship_tests;
