// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The proof that a rule saw the whole domain of its model (AD-363, AD-378).
//!
//! `Model::scope` gives a `Scope` with a brand: a lifetime that only this call has. The proof
//! `ScopeComplete` carries the brand of its model, and `Scope::pass` takes only a proof of the
//! same brand. So a proof cannot be used with another model, cannot outlive its scope, and no
//! other module or crate can make one. A proof is not `Clone`: `pass` uses it up, so one proof
//! gives one PASS.
//!
//! `Scope::complete` makes the proof for one rule of the contract of the model (slice S4). It
//! reads the state of the scope that the model made one time (`proof.rs`), then what only the
//! rule has: its receipt (the rule selects a module of the reply) and its undecided positions (a
//! dynamic import that reaches it). A rule kind whose receipt the model does not know gives no
//! proof (`Unsupported::Rule`): the slice of that kind adds its receipt here.
//!
//! The use that compiles:
//!
//! ```
//! fn decide(model: &archkeel_model::Model, rule: &archkeel_contract::Rule)
//!     -> Option<archkeel_model::Decision> {
//!     model.scope(|scope| scope.complete(rule).ok().map(|proof| scope.pass(proof)))
//! }
//! ```
//!
//! A proof of one model cannot decide a rule of another model:
//!
//! ```compile_fail,E0521
//! fn decide(a: &archkeel_model::Model, b: &archkeel_model::Model, rule: &archkeel_contract::Rule) {
//!     a.scope(|a| b.scope(|b| a.complete(rule).ok().map(|proof| b.pass(proof))));
//! }
//! ```
//!
//! A proof cannot leave its scope:
//!
//! ```compile_fail,E0521
//! fn keep(model: &archkeel_model::Model, rule: &archkeel_contract::Rule) {
//!     let mut proof = None;
//!     model.scope(|scope| proof = scope.complete(rule).ok());
//!     drop(proof);
//! }
//! ```
//!
//! A crate outside the model cannot make the proof:
//!
//! ```compile_fail,E0603
//! fn forge<'id>() -> archkeel_model::scope::ScopeComplete<'id> {
//!     archkeel_model::scope::ScopeComplete { brand: std::marker::PhantomData, rule: String::new() }
//! }
//! ```

use std::collections::BTreeSet;
use std::marker::PhantomData;

use archkeel_contract::fixed_runtime_load::FixedRuntimeLoadRule;
use archkeel_contract::{head_of, Rule, RuleKind};

use crate::causes::{Cause, Held};
use crate::gap_effects::{effect_window_kinds, WindowKind};
use crate::gaps::Window;
use crate::model::Model;
use crate::reason::Reason;
use crate::receipts::{GapScope, ScanProof};
use crate::scope_order::RunCoverage;
use crate::verdict::Decision;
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

/// The proof that the model of the brand `'id` saw the whole scope of one rule of its run.
#[derive(Debug)]
pub struct ScopeComplete<'id> {
    brand: Brand<'id>,
    rule: String,
}

/// The model of one `Model::scope` call, with its brand.
#[derive(Debug)]
pub struct Scope<'id, 'm> {
    pub(crate) model: &'m Model,
    _brand: Brand<'id>,
}

impl Model {
    /// The PASS of a rule with no observed violations, or the reason it has none. Only the model
    /// can mint the PASS; `eval` turns the reason into an UNKNOWN (AD-2260, rule 13).
    pub fn prove_scope(&self, rule: &Rule) -> Result<Decision, Reason> {
        self.scope(|scope| scope.complete(rule).map(|proof| scope.pass(proof)))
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

    /// The PASS of a rule that reads only the layout, or the reason it has none.
    pub fn prove_layout(&self, rule: String) -> Result<Decision, Reason> {
        match self.layout_state() {
            crate::proof::State::Complete => Ok(self.scope(|scope| {
                scope.pass(ScopeComplete {
                    brand: PhantomData,
                    rule,
                })
            })),
            crate::proof::State::Incomplete(reason) => Err(reason.clone()),
            crate::proof::State::Unread(part) => Err(part.clone().into()),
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

    /// The PASS of the window inventory, or why the inventory is not complete.
    pub fn prove_window_inventory(&self, rule: &FixedRuntimeLoadRule) -> Result<Decision, Reason> {
        self.window_inventory()?;
        Ok(self.scope(|scope| {
            scope.pass(ScopeComplete {
                brand: PhantomData,
                rule: rule.windows_id(),
            })
        }))
    }

    /// Every window of the run, approved or open.
    pub fn window_findings(&self) -> Vec<Window> {
        self.graph()
            .windows()
            .values()
            .chain(self.page_boundary.windows.values())
            .cloned()
            .collect()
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
        if self.graph().windows().is_empty()
            || matches!(rule, Rule::AllowedDependency(_) | Rule::FileSize(_))
        {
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
        let approved = crate::gap_effects::assumed(self, rule)
            .into_iter()
            .filter(|horse| {
                self.graph()
                    .windows()
                    .get(&horse.gap)
                    .is_some_and(|window| window.approval.is_some())
            })
            .map(|horse| horse.gap.as_str());
        crate::gap_effects::window_ids(self, rule)
            .chain(approved)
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

    /// Runtime edge windows that leave the UML written inventory unchanged.
    pub fn uml_edge_windows(&self) -> Vec<String> {
        self.graph()
            .observed()
            .effect_gaps
            .iter()
            .filter(|gap| {
                crate::gap_effects::outgoing_edges(&gap.effect)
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

    /// The scope proof of one rule of the contract of this model, or the reason that it has
    /// none. The causes are read in the one order of `scope_order.rs`: a fact that makes the scope
    /// incomplete comes before a part that the core cannot read (with a fact, the reference
    /// engine gives UNKNOWN too).
    pub fn complete(&self, rule: &Rule) -> Result<ScopeComplete<'id>, Reason> {
        crate::scope_order::rule(self.model, rule)?;
        Ok(ScopeComplete {
            brand: PhantomData,
            rule: head_of(rule).id().as_text().to_owned(),
        })
    }

    /// Every cause that holds `rule`, the first one first (AD-1330). Empty when the scope of the rule is complete.
    pub fn causes(&self, rule: &Rule) -> Vec<Reason> {
        crate::scope_order::rule_causes(self.model, rule)
    }

    /// The scope causes for the audit, including unresolved imports masked by a coverage gap.
    pub fn audit_causes(&self, rule: &Rule) -> Vec<Reason> {
        crate::scope_order::audit_causes(self.model, rule)
    }

    /// The scope state of the whole run: `Ok` only when the model has no cause and no unread
    /// part. The status of a frame reads it (lead decision L-35b): a run whose scope is not
    /// complete is never PASS, also with zero rules. It reads the same sources as `complete`, in
    /// the run order of `scope_order.rs`.
    ///
    /// Slice S7 (AD-384): each kept pair gap holds the run. AD-418: a gap that the drop rule
    /// drops holds the run when it can change a rule of the contract; one that changes no rule
    /// cannot change the run, as in the reference engine, which forgets it.
    pub fn run(&self) -> Result<(), Reason> {
        crate::scope_order::run(self.model, RunCoverage::All)
    }

    /// The run holds in proof order, and whether a pair state can hide another hold.
    pub fn run_causes(&self) -> (Vec<Reason>, bool) {
        crate::scope_order::run_causes(self.model)
    }

    /// The scope proof of the UML target row `id` (AD-494): the scope of the whole run must be
    /// complete, because a target can name each component. The caller passes only a target whose
    /// every assessment passes (`uml::compare`).
    fn uml_complete(&self, id: &str, modules: &[&str]) -> Result<ScopeComplete<'id>, Reason> {
        self.uml_run(modules, RunCoverage::All)?;
        Ok(ScopeComplete {
            brand: PhantomData,
            rule: id.to_owned(),
        })
    }

    /// The scope of the run for the UML target row (AD-494): the run is complete, and no pair
    /// gap that the drop rule drops touches a module that the target names. `run` lets such a
    /// gap hold only the rules of the contract, but the gap can be an import edge between two
    /// modules of the target, so it holds the row for a PASS and for a FAIL.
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

    /// PASS, with a proof of this scope.
    /// The PASS names the rule of the proof and the serial of the model.
    pub fn pass(&self, proof: ScopeComplete<'id>) -> Decision {
        let ScopeComplete { brand: _, rule } = proof;
        Decision::passed(rule, self.model.serial())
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

/// The PASS of the UML target row `id` of the root model, with the scope proof of the run
/// (AD-494).
pub(crate) fn uml_pass(model: &Model, id: &str, modules: &[&str]) -> Result<Decision, Reason> {
    model.scope(|scope| {
        scope
            .uml_complete(id, modules)
            .map(|proof| scope.pass(proof))
    })
}

/// True when UML can decide an absence in its written inventory.
pub(crate) fn uml_run(model: &Model, modules: &[&str]) -> bool {
    model
        .scope(|scope| scope.uml_run(modules, RunCoverage::Written))
        .is_ok()
}
