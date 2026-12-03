// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The engine of one run: it keeps the contract and the reply and gives each request to the
//! module that answers it. Each request has a file of its own (`contract`, `ingest`, `rules`,
//! `sections`, `report`), so that the slices change different files.

use archkeel_contract::policy::ContractTree;
use archkeel_contract::Contract;
use archkeel_model::{Graph, Input, Model, ModelTree, Needs, Reason, Settings};
use archkeel_store::Ingested;
use std::collections::{BTreeMap, BTreeSet};

#[cfg(any(test, feature = "harness"))]
use crate::contract::ContractInput;
use crate::contract::{ContractState, Usable};
use crate::ingest::ReplyState;
use crate::request::Request;
use crate::sections::SectionAnswer;
use archkeel_report::{Named, Ruling};

#[cfg(test)]
thread_local! {
    /// The number of evaluation dispatches in one scan.
    pub(crate) static EVALUATIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The answer to one request.
#[derive(Debug)]
pub(crate) enum Answer {
    #[cfg(test)]
    Contract(ContractState),
    Reply(ReplyState),
    Sections(Vec<SectionAnswer>),
    /// The ruling of the report, or why the frame breaks a rule of the report (no frame).
    Rules(Box<Result<Ruling, String>>),
    Report(Reason),
    Settings,
}

/// One run: the parsed contract, the validated reply, the settings and what they derive.
#[derive(Default)]
pub(crate) struct Engine {
    /// The root contract and the rules of its inside contracts (AD-379).
    contract: Option<Usable>,
    reply: Option<Ingested>,
    settings: Option<Settings>,
    /// The derivation of the inputs above, made at the first request that needs it and dropped
    /// when an input changes. So a run derives its model one time (#1059).
    derived: Option<Derived>,
    /// The number of derivations of this run; a test reads it.
    derivations: usize,
}

/// What the inputs of a run derive: the model, or only its reply part, or neither, with the
/// reason of each missing part.
enum Derived {
    Model(Box<ModelTree>),
    Graph(Box<Graph>, Reason),
    Neither { graph: Reason, model: Reason },
}

impl Derived {
    /// The reply part of the model, or the reason that the run has none.
    fn graph(&self) -> Result<&Graph, Reason> {
        match self {
            Derived::Model(models) => Ok(models.root().graph()),
            Derived::Graph(graph, _) => Ok(graph.as_ref()),
            Derived::Neither { graph, .. } => Err(graph.clone()),
        }
    }

    /// The model of the root contract, or the reason that the run has none: a missing contract,
    /// reply or settings.
    fn model(&self) -> Result<&Model, Reason> {
        self.models().map(ModelTree::root)
    }

    /// The model of each contract of the tree (AD-385), or the reason that the run has none.
    fn models(&self) -> Result<&ModelTree, Reason> {
        match self {
            Derived::Model(models) => Ok(models),
            Derived::Graph(_, model) | Derived::Neither { model, .. } => Err(model.clone()),
        }
    }
}

impl Engine {
    pub(crate) fn topology(
        &mut self,
        ruling: &Ruling,
        links: &BTreeMap<String, BTreeSet<String>>,
    ) -> crate::topology_projection::Topology {
        self.derived();
        let models = self
            .derived
            .as_ref()
            .map_or_else(|| Err(Reason::MissingInput(Input::Reply)), Derived::models);
        crate::topology_projection::project(models, self.reply(), ruling, links)
    }

    /// The `explain` part of the frame (AD-484): the ruling copies the shape of each rule, the
    /// path of each cycle and the holds; the coverage gaps of the reply come from its graph.
    pub(crate) fn explain(&mut self, ruling: &Ruling) -> archkeel_report::Explain {
        self.derived();
        let graph = self
            .derived
            .as_ref()
            .and_then(|derived| derived.graph().ok());
        ruling.explain(
            graph.map(Graph::coverage_gaps).unwrap_or_default(),
            graph.map(Graph::unresolved_imports).unwrap_or_default(),
        )
    }

    pub(crate) fn answer(&mut self, request: Request) -> Answer {
        match request {
            #[cfg(test)]
            Request::Contract(input) => Answer::Contract(self.take_contract(&input)),
            #[cfg(any(test, feature = "harness"))]
            Request::Ingest {
                reply,
                inflate_limit,
            } => {
                let (state, ingested) =
                    crate::ingest::collected(Self::validate_reply(&reply, inflate_limit));
                self.reply = ingested;
                self.derived = None;
                Answer::Reply(state)
            }
            Request::Collected(collected) => {
                let (state, ingested) = crate::ingest::collected(*collected.0);
                self.reply = ingested;
                self.derived = None;
                Answer::Reply(state)
            }
            Request::Settings(settings) => {
                self.settings = Some(settings);
                self.derived = None;
                Answer::Settings
            }
            Request::Sections(sections) if sections.is_empty() => Answer::Sections(Vec::new()),
            Request::Sections(sections) => {
                let (_, derived) = self.derived();
                #[cfg(test)]
                EVALUATIONS.with(|count| count.set(count.get() + 1));
                let outcomes = crate::rules::outcomes(derived.models());
                let derivation = (derived.graph(), derived.model());
                Answer::Sections(crate::sections::answer(derivation, &outcomes, &sections))
            }
            Request::Rules(named) => {
                Answer::Rules(Box::new(self.rule(named, false).map(|(ruling, _)| ruling)))
            }
            Request::Report => Answer::Report(crate::report::answer()),
        }
    }

    /// The ruling of a request: with the links of the edges to their rules when the request builds
    /// the topology, else with no link.
    pub(crate) fn ruled(
        &mut self,
        named: Named,
        topology: bool,
    ) -> Result<(Ruling, BTreeMap<String, BTreeSet<String>>), String> {
        #[cfg(test)]
        EVALUATIONS.with(|count| count.set(count.get() + 1));
        if topology {
            return self.rule(named, true);
        }
        match self.answer(Request::Rules(named)) {
            Answer::Rules(ruling) => (*ruling).map(|ruling| (ruling, BTreeMap::new())),
            other => Err(format!("unexpected answer {other:?}")),
        }
    }

    /// The ruling of the report over the model and the gaps of the request and of the core.
    pub(crate) fn rule(
        &mut self,
        mut named: Named,
        keep_links: bool,
    ) -> Result<(Ruling, BTreeMap<String, BTreeSet<String>>), String> {
        let tree = self.contract.as_ref().map(crate::rules::Tree::of);
        let (contract, derived) = self.derived();
        let models = derived.models();
        let core = crate::rules::named(contract, models.clone(), tree);
        named.rules.extend(core.rules);
        named.notes.extend(core.notes);
        named.hold = named.hold.or(core.hold);
        if named.contract.is_none() {
            named.contract = core.contract;
            named.contract_kind = core.contract_kind;
        }
        crate::rules::ruling(models.as_ref().map(|models| *models), named, keep_links)
    }

    /// Install the contract tree that preparation validated for this scan.
    pub(crate) fn install_contract(&mut self, contract: Usable) -> ContractState {
        let state = contract.state();
        self.contract = Some(contract);
        self.derived = None;
        state
    }

    /// Load supplied bytes for a harness request, which does not start a collector.
    #[cfg(any(test, feature = "harness"))]
    pub(crate) fn take_contract(&mut self, input: &ContractInput) -> ContractState {
        let contract = crate::contract::load(input).and_then(|contract| {
            let refusal = crate::capability::Capability::harness_refusal(self.reply(), &contract);
            refusal.map_or(Ok(contract), |reason| Err(ContractState::Refused(reason)))
        });
        match contract {
            Ok(contract) => self.install_contract(contract),
            Err(state) => {
                self.contract = None;
                self.derived = None;
                state
            }
        }
    }

    /// The validated reply of the run, when the store accepted one.
    pub(crate) fn reply(&self) -> Option<&Ingested> {
        self.reply.as_ref()
    }

    /// The usable contract: the root and the rules of its inside contracts.
    pub(crate) fn usable(&self) -> Option<&Usable> {
        self.contract.as_ref()
    }

    /// The contract and the derivation of the inputs. The derivation is made one time and kept
    /// until an input changes.
    fn derived(&mut self) -> (Option<&Contract>, &Derived) {
        let contract = self.contract.as_ref().map(|usable| &usable.root);
        let tree = self
            .contract
            .as_ref()
            .and_then(|usable| usable.tree.as_ref());
        let needs = self
            .contract
            .as_ref()
            .map(Usable::needs)
            .unwrap_or_default();
        let (reply, settings) = (&self.reply, &self.settings);
        let derivations = &mut self.derivations;
        let derived = self.derived.get_or_insert_with(|| {
            *derivations += 1;
            let inputs = (reply.as_ref(), settings.as_ref());
            derive_model(contract, tree, inputs, &needs)
        });
        (contract, derived)
    }

    /// The usable contract and the models of the run, derived one time (AD-466).
    pub(crate) fn inputs(&mut self) -> (Option<&Usable>, Result<&ModelTree, Reason>) {
        self.derived();
        let missing = Reason::MissingInput(Input::Contract);
        let models = self.derived.as_ref().map_or(Err(missing), Derived::models);
        (self.contract.as_ref(), models)
    }

    /// The graph of the root model, when the run derived models (AD-546: the budgets read it).
    pub(crate) fn graph(&self) -> Option<&archkeel_model::Graph> {
        let derived = self.derived.as_ref()?;
        derived.models().ok().map(|models| models.root().graph())
    }

    /// The model of each contract of the tree, when the run derived models (AD-1330: the baseline keys read them).
    pub(crate) fn tree(&self) -> Option<&ModelTree> {
        self.derived.as_ref()?.models().ok()
    }

    /// Validate the collector facts at the harness byte boundary too (AD-688).
    #[cfg(any(test, feature = "harness"))]
    pub(crate) fn validate_reply(reply: &[u8], inflate_limit: u64) -> Result<Ingested, String> {
        archkeel_store::ingest_reply(reply, inflate_limit).and_then(|ingested| {
            archkeel_collect::check(&ingested.reply().facts).map(|()| ingested)
        })
    }

    /// Derive the model for the accepted commit and return only its availability.
    #[cfg(any(test, feature = "harness"))]
    pub(crate) fn require_model(
        reply: Ingested,
        settings: Settings,
        input: ContractInput,
    ) -> Result<(), Reason> {
        let mut engine = Self {
            reply: Some(reply),
            settings: Some(settings),
            ..Self::default()
        };
        engine.take_contract(&input);
        let (_, derived) = engine.derived();
        derived.models().map(|_| ())
    }

    /// The number of derivations of this run.
    #[cfg(test)]
    fn derivations(&self) -> usize {
        self.derivations
    }
}

/// Derive the reply part, then the models when the run has a contract: one model for each
/// contract of a tree (AD-385).
fn derive_model(
    contract: Option<&Contract>,
    tree: Option<&ContractTree>,
    (reply, settings): (Option<&Ingested>, Option<&Settings>),
    needs: &Needs,
) -> Derived {
    let graph = match (reply, settings) {
        (Some(reply), Some(settings)) => Graph::derive_for(reply, settings.clone(), needs),
        (None, _) => Err(Reason::MissingInput(Input::Reply)),
        (_, None) => Err(Reason::MissingInput(Input::Settings)),
    };
    let Some(contract) = contract else {
        let model = Reason::MissingInput(Input::Contract);
        return match graph {
            Ok(graph) => Derived::Graph(Box::new(graph), model),
            Err(graph) => Derived::Neither { graph, model },
        };
    };
    let models = |graph| match tree {
        Some(tree) => ModelTree::tree(tree, graph),
        None => ModelTree::of(contract, graph),
    };
    match graph.map(models) {
        Ok(Ok(models)) => Derived::Model(Box::new(models)),
        Ok(Err(refused)) => {
            let (graph, model) = *refused;
            Derived::Graph(Box::new(graph), model)
        }
        Err(graph) => Derived::Neither {
            model: graph.clone(),
            graph,
        },
    }
}

#[cfg(test)]
#[path = "engine_tests.rs"]
pub(crate) mod tests;

#[cfg(test)]
#[path = "import_level_tests.rs"]
pub(crate) mod import_level;
