// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The model of one run: what the contract and the reply give, derived once.

use std::collections::HashMap;
use std::sync::Arc;

use archkeel_contract::{Component, Contract};
use archkeel_facts::envelope::ExcludedSource;

use crate::gaps::{CoverageGap, Window, WindowComponent, WindowOrigin};
use crate::graph::Graph;
use crate::ids::{ComponentId, ModuleId, Table};
use crate::imports::OwnedImport;
use crate::ownership;
use crate::page_boundary::PageBoundary;
use crate::pair_gaps::{self, PairGap};
use crate::reason::{Reason, Unsupported};
use crate::settings::Producer;

/// The model of one contract of a run: the contract, the reply part (`Graph`), the components,
/// the owner of each module and the state of the scope (made one time, slice S4).
#[derive(Debug)]
pub struct Model {
    contract: Contract,
    components: Table<ComponentId, Component>,
    owners: HashMap<ModuleId, ComponentId>,
    graph: Arc<Graph>,
    pairs: Vec<PairGap>,
    pub(crate) page_boundary: PageBoundary,
    serial: u64,
}

/// The serial of the next model: a PASS decision names the model that made it (AD-378).
static SERIALS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// The one component of `model` that claims a module name, or `None` when zero or many claim it.
pub fn owner_of(model: &Model, module: &str) -> Option<ComponentId> {
    ownership::owner_of_table(model.components(), module)
}

impl Model {
    /// Observed imports between uniquely owned components, in the selected source domain.
    pub fn observed_crossings<'m>(&'m self) -> impl Iterator<Item = OwnedImport<'m>> {
        let mut owners = HashMap::new();
        let mut owner = move |name: &'m str| {
            *owners
                .entry(name)
                .or_insert_with(|| ownership::owner_of_table(self.components(), name))
        };
        self.graph().imports().iter().filter_map(move |import| {
            let (from, to) = (
                owner(import.source_module())?,
                owner(import.target_module())?,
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
                            "directory ownership: two components share one directory",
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
        let owners = ownership::owners(&components, modules.iter());
        // Eval reads the pairs in each rule's scope, even when the tree keeps them for run coverage.
        let pairs = pair_gaps::pairs(&components, &graph);
        let page_boundary = PageBoundary::read(&graph, static_serving);
        Model {
            contract,
            components,
            owners,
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

    /// The symbol table of one profile graph, when populated and unbroken.
    pub fn profile_symbols<'a>(&self, graph: &'a Graph) -> Option<&'a crate::symbols::Symbols> {
        graph.symbols().filter(|s| s.broken.is_none())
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
        self.graph
            .written_doors()
            .map_or(&[][..], |doors| doors.platform_coverage())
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

    /// The number of components in the model.
    pub fn component_count(&self) -> usize {
        self.components.len()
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
    pub fn window_source(&self, window: &Window) -> Option<ModuleId> {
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

    /// The observed files excluded from the source scope.
    pub fn excluded_sources(&self) -> &[ExcludedSource] {
        &self.graph().observed().excluded_sources
    }

    /// Resolve an import's semantic target module for intra-crate Rust module-cycle analysis,
    /// omitting pure parent-to-child facade re-exports whose complete route proves containment.
    pub fn semantic_target<'a>(
        &self,
        import: &'a crate::imports::Import,
        known_modules: impl Fn(&str) -> bool,
    ) -> Option<&'a str> {
        let is_facade = self
            .graph
            .analysis_of(import.source_module())
            .is_some_and(|analysis| analysis.static_facade_reexports);
        let package_of = |name: &str| {
            self.graph
                .module_rows()
                .find(|(_, row)| row.name() == name)
                .map(|(_, row)| row.package())
        };
        crate::edges::semantic_target(import, known_modules, is_facade, |a, b| {
            package_of(a)
                .zip(package_of(b))
                .is_some_and(|(pa, pb)| pa == pb)
        })
    }
}

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
