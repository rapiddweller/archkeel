// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Assign coverage evidence and unresolved observations to the subject that reads them.

use std::collections::BTreeSet;
use std::marker::PhantomData;

use archkeel_contract::{Rule, RuleKind};

use crate::causes::{Cause, Held};
use crate::gap_effects::{effect_window_kinds, WindowKind};
use crate::gaps::Window;
use crate::model::Model;
use crate::reason::Reason;
use crate::receipts::{GapScope, ScanProof};
use crate::scope_order::RunCoverage;
use crate::window_effects;

use crate::brand::Brand;

/// The possible window links of a kind. Selectors and rule options narrow the links in a scan.
pub fn rule_window_kinds(kind: RuleKind) -> Vec<WindowKind> {
    let pair = crate::pair_gaps::reads_dispatch_windows(kind).then_some(WindowKind::PairDispatch);
    let dynamic =
        crate::scope_receipt::reads_dynamic_imports(kind).then_some(WindowKind::DynamicImport);
    pair.into_iter()
        .chain(dynamic)
        .chain(effect_window_kinds(kind))
        .collect()
}

/// The model of one `Model::scope` call, with its brand.
#[derive(Debug)]
pub struct Scope<'id, 'm> {
    pub(crate) model: &'m Model,
    _brand: Brand<'id>,
}

impl Model {
    /// Matched reach declarations whose stated effect touches this rule.
    pub fn reaches_read_by(&self, rule: &Rule) -> Vec<&crate::Applied> {
        crate::gap_effects::assumed(self, rule)
    }

    /// Whether this rule's read set contains only files and their layout.
    pub fn reads_layout_only(&self, rule: &Rule) -> bool {
        crate::gap_effects::reads_layout_only(self, rule)
    }

    /// Whether the scan has a complete, available written-site receipt.
    pub fn written_sites_observed(&self) -> bool {
        self.has_written_coverage()
    }

    /// Whether the model assigned any page load using the static serving declaration.
    pub fn has_static_page_loads(&self) -> bool {
        self.page_boundary.uses_static_serving
    }

    /// The ordered causes that hold a rule.
    pub fn rule_causes(&self, rule: &Rule) -> Vec<Reason> {
        self.scope(|scope| scope.causes(rule))
    }

    /// The unresolved Rust written sites that a rule reads, whatever the verdict of the rule
    /// (AD-2260 rule 12: coverage stays visible).
    pub fn written_site_holds(&self, rule: &Rule) -> Option<Reason> {
        match crate::written_doors::written_receipt(self, rule) {
            Err(held @ Reason::NotComplete(Cause::WrittenSites(_))) => Some(held),
            _ => None,
        }
    }

    /// The ordered causes for the audit, including masked imports.
    pub fn audit_rule_causes(&self, rule: &Rule) -> Vec<Reason> {
        self.scope(|scope| scope.audit_causes(rule))
    }

    /// The coverage of the whole run, or its first hold.
    pub fn run_coverage(&self) -> Result<(), Reason> {
        crate::scope_order::run(self, RunCoverage::All)
    }

    /// The run causes and whether they account for every incomplete scope.
    pub fn run_causes(&self) -> (Vec<Reason>, bool) {
        self.scope(|scope| scope.run_causes())
    }

    /// Run `check` with the branded scope of this model.
    pub fn scope<R>(&self, check: impl for<'id> FnOnce(Scope<'id, '_>) -> R) -> R {
        check(Scope {
            model: self,
            _brand: PhantomData,
        })
    }
    /// The hold of the fixed runtime load rule: loader gaps that no window states.
    pub fn runtime_load_hold(&self) -> Option<Reason> {
        crate::gap_class::Scoped::of(
            self.graph()
                .observed()
                .runtime_load_gaps
                .iter()
                .filter(|id| !self.graph().windows().contains_key(*id))
                .cloned()
                .collect(),
            vec![crate::gap_class::Doubt::RuntimeLoad],
        )
        .map(|held| Cause::ScopedGaps(held).into())
    }

    /// The missing layout evidence, if any.
    pub fn layout_hold(&self) -> Option<Reason> {
        match self.layout_state() {
            crate::proof::State::Complete => None,
            crate::proof::State::Incomplete(reason) => Some(reason.clone()),
            crate::proof::State::Unread(part) => Some(part.clone().into()),
        }
    }

    /// The runtime loader windows that the mandatory fixed-load rule reads.
    pub fn runtime_load_windows(&self) -> Vec<String> {
        self.graph()
            .observed()
            .runtime_load_gaps
            .iter()
            .filter(|id| self.graph().windows().contains_key(*id))
            .cloned()
            .collect()
    }

    /// The missing window inventory evidence, if any.
    pub fn window_inventory_hold(&self) -> Option<Reason> {
        self.window_inventory().err()
    }

    /// What the producer reports about collection of the requested window inventory.
    pub fn window_collection(&self) -> Option<archkeel_facts::envelope::CollectionState> {
        self.graph().observed().window_collection
    }

    /// Every window of the run, approved or open.
    pub fn window_findings(&self) -> Vec<Window> {
        self.windows().cloned().collect()
    }

    /// Each observed runtime window, with no approval decision.
    pub fn windows(&self) -> impl Iterator<Item = &Window> {
        self.graph()
            .windows()
            .values()
            .chain(self.page_boundary.windows.values())
    }

    fn window_inventory(&self) -> Result<(), Reason> {
        use crate::proof::State;
        if let Some(held) = self.page_boundary.hold() {
            return Err(held);
        }
        if let Some(held) = crate::gap_class::Scoped::of(
            self.graph()
                .coverage_gaps()
                .iter()
                .filter(|gap| gap.window_inventory_incomplete)
                .map(|gap| gap.id.clone())
                .collect(),
            vec![crate::gap_class::Doubt::WindowInventory],
        ) {
            return Err(Cause::ScopedGaps(held).into());
        }
        match self.layout_state() {
            State::Incomplete(reason) => Err(reason.clone()),
            State::Unread(part) => Err(part.clone().into()),
            State::Complete if !self.graph().observed().inventory_complete => Err(Cause::Receipt(
                "the collector did not read and parse each selected file",
            )
            .into()),
            State::Complete
                if self
                    .graph()
                    .observed()
                    .rust_indirect_calls
                    .as_ref()
                    .is_some_and(|inventory| !inventory.complete) =>
            {
                Err(Cause::Receipt(
                    "the Rust production build did not enumerate every indirect call site",
                )
                .into())
            }
            State::Complete => Ok(()),
        }
    }

    /// Each window that intersects the rule's read set.
    pub fn rule_windows(&self, rule: &Rule) -> Vec<String> {
        if self.graph().windows().is_empty() || matches!(rule, Rule::FileSize(_)) {
            return Vec::new();
        }
        let reading =
            crate::pair_gaps::reads(rule, self.contract().components(), self.contract().rules());
        let pairs = self.pairs();
        let pair_ids = pairs
            .kept
            .iter()
            .chain(&pairs.dropped)
            .filter(|gap| window_effects::reads_window(self, gap, &reading, rule))
            .map(|gap| gap.id.as_str());
        let declared_window_ids = crate::gap_effects::assumed(self, rule)
            .into_iter()
            .filter(|horse| self.graph().windows().contains_key(&horse.gap))
            .map(|horse| horse.gap.as_str());
        crate::gap_effects::window_ids(self, rule)
            .chain(declared_window_ids)
            .chain(
                pair_ids
                    .chain(crate::scope_receipt::dynamic_imports(self, rule))
                    .filter(|id| self.graph().windows().contains_key(*id)),
            )
            .collect::<BTreeSet<_>>()
            .into_iter()
            .map(str::to_owned)
            .collect()
    }

    /// Runtime edge windows whose observed source the caller reads.
    pub fn edge_windows(&self, reads: impl Fn(&str) -> bool) -> Vec<String> {
        self.graph()
            .observed()
            .effect_gaps
            .iter()
            .filter(|gap| {
                matches!(&gap.effect, archkeel_facts::data::GapEffect::Edges { sources }
                    if sources.iter().any(|source| reads(source.as_str())))
                    && self.graph().windows().contains_key(&gap.id)
            })
            .map(|gap| gap.id.clone())
            .collect()
    }
}

impl<'id, 'm> Scope<'id, 'm> {
    /// The model of this scope.
    pub fn model(&self) -> &'m Model {
        self.model
    }

    /// Every cause that holds `rule`, the first one first (AD-1330). Empty when the scope of the rule is complete.
    pub fn causes(&self, rule: &Rule) -> Vec<Reason> {
        crate::scope_order::rule_causes(self.model, rule)
    }

    /// The scope causes for the audit, including unresolved imports masked by a coverage gap.
    pub fn audit_causes(&self, rule: &Rule) -> Vec<Reason> {
        crate::scope_order::audit_causes(self.model, rule)
    }

    /// The run holds in proof order, and whether a pair state can hide another hold.
    pub fn run_causes(&self) -> (Vec<Reason>, bool) {
        crate::scope_order::run_causes(self.model)
    }

    /// The scope of the run for the UML target row (AD-494): the run is complete, and no pair
    /// gap that the drop rule drops touches a module that the target names. `Model::run_coverage` lets such a
    /// gap hold only the rules of the contract, but the gap can be an import edge between two
    /// modules of the target, so it holds the comparison even if some observations differ.
    fn uml_run(&self, modules: &[&str], coverage: RunCoverage) -> Result<(), Reason> {
        crate::scope_order::run(self.model, coverage)?;
        let touched = self.model.pairs().dropped.iter().filter(|gap| {
            modules.contains(&gap.source.as_str()) || modules.contains(&gap.target.as_str())
        });
        match Held::with_ids(touched.map(crate::scope_receipt::identity)) {
            Some(held) => Err(Reason::NotComplete(Cause::AllowedPairGaps(held))),
            None => Ok(()),
        }
    }
}

impl<'id, 'm> Scope<'id, 'm> {
    /// The gap scope of one rule, or the kept gaps that can change what it reads.
    pub fn gaps(&self, rule: &Rule) -> Result<GapScope<'id>, Reason> {
        crate::scope_receipt::gap_scope(self.model(), rule)
    }

    /// The scan proof of the model: the bound roots and the module files of the reply.
    pub fn scan(&self) -> Result<ScanProof<'id, 'm>, Reason> {
        crate::scope_receipt::scan_proof(self.model())
    }
}

/// A UML target can name each component, so it needs coverage of the whole run (AD-494).
pub(crate) fn uml_coverage(model: &Model, modules: &[&str]) -> Result<(), Reason> {
    model.scope(|scope| scope.uml_run(modules, RunCoverage::Written))
}

/// True when UML can decide an absence in its written inventory.
pub(crate) fn uml_run(model: &Model, modules: &[&str]) -> bool {
    model
        .scope(|scope| scope.uml_run(modules, RunCoverage::Written))
        .is_ok()
}
