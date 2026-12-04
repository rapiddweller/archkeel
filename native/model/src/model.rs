// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The model of one run: what the contract and the reply give, derived once.

use std::collections::HashMap;
use std::sync::Arc;

use archkeel_contract::{Component, Contract};
use archkeel_facts::envelope::ExcludedSource;
use archkeel_store::Ingested;

use crate::domain::Domain;
use crate::gaps::{CoverageGap, Window, WindowComponent, WindowOrigin};
use crate::graph::Graph;
use crate::ids::{ComponentId, ModuleId, Table};
use crate::imports::OwnedImport;
use crate::ownership;
use crate::page_boundary::PageBoundary;
use crate::pair_gaps::{self, Pairs};
use crate::reason::{Reason, Unsupported};
use crate::settings::{Producer, Settings};

/// The module and evidence that EVAL needs to report a missing unique owner.
pub struct UnassignedModule<'a> {
    /// The held module.
    pub module: ModuleId,
    /// The module name.
    pub name: &'a str,
    /// The fact that records the module.
    pub fact_id: &'a str,
    /// The evidence for the module fact.
    pub evidence: &'a str,
}

/// The model of one contract of a run: the contract, the reply part (`Graph`), the components,
/// the owner of each module and the state of the scope (made one time, slice S4). The model of
/// an inside contract has the source domain of its mount (AD-385); the models of one tree share
/// the reply part and the scope state.
#[derive(Debug)]
pub struct Model {
    contract: Contract,
    components: Table<ComponentId, Component>,
    owners: HashMap<ModuleId, ComponentId>,
    graph: Arc<Graph>,
    clipped_parent: Option<String>,
    pairs: Pairs,
    pub(crate) page_boundary: PageBoundary,
    serial: u64,
    domain: Option<Domain>,
}

/// The serial of the next model: a PASS decision names the model that made it (AD-378).
static SERIALS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

impl Model {
    /// Observed imports between uniquely owned components, in the selected source domain.
    pub fn observed_crossings<'m>(&'m self) -> impl Iterator<Item = OwnedImport<'m>> {
        let mut owners = HashMap::new();
        let mut owner = move |name: &'m str| {
            *owners
                .entry(name)
                .or_insert_with(|| crate::owner_of(self.components(), name))
        };
        self.graph().imports().iter().filter_map(move |import| {
            if !self.selects(import.source_module()) {
                return None;
            }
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
    /// Derive the model of a contract, a validated reply and the settings of the shell.
    pub fn derive(
        contract: &Contract,
        reply: &Ingested,
        settings: Settings,
    ) -> Result<Model, Reason> {
        let graph = Graph::derive(reply, settings)?;
        Model::of(contract, graph, None).map_err(|refused| refused.1)
    }

    /// The components of a contract, in contract order: the first input of `Model::of`.
    pub fn components_of(contract: &Contract) -> Result<Table<ComponentId, Component>, Reason> {
        Table::of_rows(contract.components().to_vec()).ok_or(Reason::TooManyRows("components"))
    }

    /// The model of a contract and the reply part of the run. The reply part moves into the
    /// model, so a run derives it one time; a contract with too many components gives it back.
    pub fn of(
        contract: &Contract,
        graph: Graph,
        static_serving: Option<&str>,
    ) -> Result<Model, Box<(Graph, Reason)>> {
        // AD-385: the model of an inside contract needs the domain of its mount and the scope
        // state of its tree; only `ModelTree::tree` makes it.
        if contract.mount().is_some() {
            let reason = Reason::Unsupported(Unsupported::InsideRule);
            return Err(Box::new((graph, reason)));
        }
        let components = match Model::components_of(contract) {
            Ok(components) => components,
            Err(reason) => return Err(Box::new((graph, reason))),
        };
        Ok(Model::made(
            contract.clone(),
            components,
            Arc::new(graph),
            None,
            None,
            static_serving,
        ))
    }

    /// The model of one contract over a shared reply part, with its source domain.
    pub(crate) fn made(
        contract: Contract,
        components: Table<ComponentId, Component>,
        graph: Arc<Graph>,
        clipped_parent: Option<String>,
        domain: Option<Domain>,
        static_serving: Option<&str>,
    ) -> Model {
        let modules = graph.modules();
        let owners = match &domain {
            Some(domain) => {
                let held = domain.held().iter();
                let rows = held.filter_map(|id| modules.get(*id).map(|row| (*id, row)));
                ownership::owners(&components, rows)
            }
            None => ownership::owners(&components, modules.iter()),
        };
        // Slice S7 (AD-384). In a tree each gap is already a cause of the shared state (AD-385).
        let pairs = pair_gaps::pairs(&contract, &components, &graph);
        let page_boundary = PageBoundary::read(&graph, static_serving);
        Model {
            contract,
            components,
            owners,
            graph,
            clipped_parent,
            pairs,
            page_boundary,
            serial: SERIALS.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            domain,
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

    /// The parent key when clipping removed an outside claim.
    pub fn clipped_parent(&self) -> Option<&str> {
        self.clipped_parent.as_deref()
    }

    /// The pair gaps of the run, classified by the drop rule (slice S7, AD-384).
    pub fn pairs(&self) -> &Pairs {
        &self.pairs
    }

    /// The number of pair gaps that the drop rule keeps. The reference engine makes each rule
    /// UNKNOWN for one; the core holds only the rules that a gap can change (AD-384).
    pub fn kept_pair_gaps(&self) -> usize {
        self.pairs.kept.len()
    }

    /// True when the profile needs a written inventory and the scan does not cover it.
    pub fn needs_written_coverage(&self) -> bool {
        self.graph.observed().analysis.written_sites_required && !self.has_written_coverage()
    }

    /// Whether the compiler reports a complete written inventory.
    pub fn has_written_coverage(&self) -> bool {
        self.graph
            .written_doors()
            .is_some_and(|doors| doors.complete() && doors.unavailable().is_none())
    }

    /// The number of gaps that state their effect (AD-564). The reference engine makes each rule
    /// UNKNOWN for one; the core holds only the rules that read the effect.
    pub fn effect_gaps(&self) -> usize {
        self.graph.observed().effect_gaps.len()
    }

    /// The module pairs `(source, target)` of the pair gaps that the drop rule dropped because the
    /// contract allows the edge. The code may use the edge: it is only not resolved.
    pub fn dropped_pair_gaps(&self) -> impl Iterator<Item = (&str, &str)> {
        let gaps = self.pairs.dropped.iter();
        gaps.map(|gap| (gap.source.as_str(), gap.target.as_str()))
    }

    /// The reply part of the model.
    pub fn graph(&self) -> &Graph {
        &self.graph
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
    pub fn file_size(
        &self,
        rule: &archkeel_contract::FileSize,
    ) -> Option<&archkeel_facts::data::file_sizes::FileSizes> {
        self.graph
            .settings()
            .file_sizes()
            .get(rule.head().id().as_text())
    }

    /// The components of the contract, in contract order.
    pub fn components(&self) -> &Table<ComponentId, Component> {
        &self.components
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

    /// The nonblank modules below `source` that this model holds without a unique owner.
    pub fn unassigned_modules(&self, source: &str) -> Vec<UnassignedModule<'_>> {
        self.graph
            .modules()
            .iter()
            .filter(|(module, row)| {
                self.holds(*module)
                    && !row.blank()
                    && ownership::in_scope(row.name(), source)
                    && self.owner(*module).is_none()
            })
            .map(|(module, row)| UnassignedModule {
                module,
                name: row.name(),
                fact_id: row.fact_id(),
                evidence: row.evidence(),
            })
            .collect()
    }

    /// The modules of the domain that a rule `source` selects (`_modules_for_rule_source` over
    /// the observed modules of the scope).
    pub fn source_modules(&self, source: &str) -> Vec<ModuleId> {
        let mut found = ownership::source_modules(&self.components, self.graph.modules(), source);
        found.retain(|module| self.holds(*module));
        found
    }

    /// True when the module lies in the source domain of this model: always for a root, and for
    /// the model of an inside contract when its mount owns the module (`source_modules`).
    pub fn holds(&self, module: ModuleId) -> bool {
        self.domain
            .as_ref()
            .is_none_or(|domain| domain.holds(module))
    }

    /// True when the module of this name lies in the source domain of this model.
    pub fn selects(&self, module: &str) -> bool {
        self.domain
            .as_ref()
            .is_none_or(|domain| domain.selects(module))
    }

    /// True when a package of the reply lies below a package of the parent of this mount
    /// (`source_roots`); always for a root.
    pub fn below_roots(&self, package: &str) -> bool {
        self.domain
            .as_ref()
            .is_none_or(|domain| domain.below_roots(package))
    }

    /// The packages and the exact modules of the parent of this mount (`source_roots`,
    /// `source_exact_modules`); none for a root.
    pub fn parent_scopes(&self) -> (&[String], &[String]) {
        self.domain.as_ref().map_or((&[], &[]), Domain::scopes)
    }

    /// The assumption that the collector states for its proofs (AD-540), if it states one.
    pub fn scope_premise(&self) -> Option<&str> {
        self.graph().observed().scope_premise.as_deref()
    }

    /// The observed files excluded from the source scope.
    pub fn excluded_sources(&self) -> &[ExcludedSource] {
        &self.graph().observed().excluded_sources
    }

    /// True for the model of an inside contract.
    pub fn is_mount(&self) -> bool {
        self.domain.is_some()
    }
}

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
