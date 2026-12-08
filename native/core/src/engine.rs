// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The engine of one run: it keeps the contract and the reply and gives each request to the
//! module that answers it. Each request has a file of its own (`contract`, `ingest`, `rules`,
//! `sections`, `report`), so that the slices change different files.

use archkeel_contract::policy::ContractTree;
use archkeel_contract::Contract;
use archkeel_facts::reason::GapKind;
use archkeel_model::{Cause, Graph, Input, ModelTree, Needs, Reason, Settings};
use archkeel_store::Ingested;

#[cfg(any(test, feature = "harness"))]
use crate::contract::ContractInput;
use crate::contract::{ContractState, Usable};
use crate::ingest::ReplyState;
use crate::request::Request;
use archkeel_report::{Named, Ruling, Section};

/// The answer to one request.
#[derive(Debug)]
pub(crate) enum Answer {
    #[cfg(test)]
    Contract(ContractState),
    Reply(ReplyState),
    /// The ruling of the report, or why the frame breaks a rule of the report (no frame).
    Report(Reason),
    Settings,
}

/// One run: the parsed contract, the validated reply, the settings and what they derive.
#[derive(Default)]
pub(crate) struct Engine {
    /// The root contract and the rules of its inside contracts (AD-379).
    contract: Option<Usable>,
    reply: Option<Ingested>,
    /// The other parts of a system run, each with its validated reply and its own settings. The model of the run
    /// joins them with the part above (`Graph::join`); a single scan has none.
    others: Vec<(Ingested, Settings)>,
    /// Why a stored reply cannot supply evidence for this run.
    producer_hold: Option<Reason>,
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

    /// The model of each contract of the tree (AD-385), or the reason that the run has none.
    fn models(&self) -> Result<&ModelTree, Reason> {
        match self {
            Derived::Model(models) => Ok(models),
            Derived::Graph(_, model) | Derived::Neither { model, .. } => Err(model.clone()),
        }
    }
}

impl Engine {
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
            Request::Report => Answer::Report(crate::report::answer()),
        }
    }

    /// Add a part to the system run: its reply and its settings. The model derives again.
    pub(crate) fn add_part(&mut self, reply: Ingested, settings: Settings) {
        self.others.push((reply, settings));
        self.derived = None;
    }

    /// The replies and settings of the further parts of a system run, in the order that they were added.
    pub(crate) fn others(&self) -> &[(Ingested, Settings)] {
        &self.others
    }

    /// The ruling and section rows from one evaluation of the model.
    pub(crate) fn rule(
        &mut self,
        mut named: Named,
        holds: crate::rules::Holds,
        keep_links: bool,
        sections: &[Section],
    ) -> Result<crate::rules::Ruled, String> {
        let tree = self.contract.as_ref().map(crate::rules::Tree::of);
        let (contract, derived) = self.derived();
        let models = derived.models();
        let core = crate::rules::named(contract, models.clone(), tree);
        named.rules.extend(core.rules);
        if let Some(reason) = models.as_ref().err().filter(|reason| {
            named.rules.is_empty()
                && matches!(
                    reason,
                    Reason::NotComplete(Cause::InputHold(GapKind::ProducerNotVerified, _))
                )
        }) {
            named.rules.insert("producer".to_owned(), reason.clone());
        }
        named.notes.extend(core.notes);
        named.hold = named.hold.or(core.hold);
        if named.contract.is_none() {
            named.contract = core.contract;
            named.contract_kind = core.contract_kind;
        }
        crate::rules::ruling(
            models.as_ref().map(|models| *models),
            derived.graph(),
            named,
            holds,
            keep_links,
            sections,
        )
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
            if let Some(reply) = self.reply() {
                let intent = contract.collection_intent();
                let producer = archkeel_collect::LanguagePrepared::language_of(reply);
                crate::capability::Capability::requirements(producer, &intent)
                    .map_err(ContractState::Refused)?;
            }
            Ok(contract)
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

    /// A reply from an unverified producer cannot prove a rule.
    pub(crate) fn hold_unverified_reply(&mut self, gap: Option<String>) {
        self.producer_hold =
            gap.map(|why| Cause::InputHold(GapKind::ProducerNotVerified, why).into());
        self.derived = None;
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
        let directories = self
            .contract
            .as_ref()
            .is_some_and(|usable| usable.directories);
        let needs = self
            .contract
            .as_ref()
            .map(Usable::needs)
            .unwrap_or_default();
        let (reply, settings) = (&self.reply, &self.settings);
        let others = &self.others;
        let producer_hold = self.producer_hold.as_ref();
        let derivations = &mut self.derivations;
        let derived = self.derived.get_or_insert_with(|| {
            *derivations += 1;
            if let Some(reason) = producer_hold {
                return Derived::Neither {
                    graph: reason.clone(),
                    model: reason.clone(),
                };
            }
            let inputs = (reply.as_ref(), settings.as_ref());
            derive_model(contract, tree, directories, (inputs, others), &needs)
        });
        (contract, derived)
    }

    /// The usable contract and the models of the run, derived one time (AD-466).
    pub(crate) fn inputs(&mut self) -> (Option<&Usable>, Result<&ModelTree, Reason>) {
        self.derived();
        (self.contract.as_ref(), self.models())
    }

    /// Read the models already derived for this run.
    pub(crate) fn models(&self) -> Result<&ModelTree, Reason> {
        let missing = Reason::MissingInput(Input::Contract);
        self.derived.as_ref().map_or(Err(missing), Derived::models)
    }

    /// The graph of the root model, when the run derived models (AD-546: the budgets read it).
    pub(crate) fn graph(&self) -> Option<&archkeel_model::Graph> {
        let derived = self.derived.as_ref()?;
        derived.models().ok().map(|models| models.root().graph())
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

/// The reply and the settings of the run, and the other parts of a system run.
type Inputs<'a> = (
    (Option<&'a Ingested>, Option<&'a Settings>),
    &'a [(Ingested, Settings)],
);

/// Derive the reply part, then the models when the run has a contract: one model for each
/// contract of a tree (AD-385).
fn derive_model(
    contract: Option<&Contract>,
    tree: Option<&ContractTree>,
    directories: bool,
    ((reply, settings), others): Inputs<'_>,
    needs: &Needs,
) -> Derived {
    let part = |reply: &Ingested, settings: &Settings| {
        let reach = contract.map_or_else(Default::default, |contract| {
            archkeel_eval::decide_reach(contract, &reply.reply().facts, settings)
        });
        Graph::derive_for(reply, settings.clone(), needs, reach)
    };
    let graph = match (reply, settings) {
        (Some(reply), Some(settings)) => part(reply, settings).and_then(|own| {
            if others.is_empty() {
                return Ok(own);
            }
            let mut graphs = vec![own];
            for (reply, settings) in others {
                graphs.push(part(reply, settings)?);
            }
            Graph::join(graphs)
                .map_err(|refusal| {
                    Reason::from(Cause::InputHold(
                        GapKind::TreeScope,
                        format!("the parts of the system cannot be joined: {refusal:?}"),
                    ))
                })
                // The rules read the evidence of one profile until they read the profiles of their components.
                .and_then(|graph| {
                    if graph.is_mixed() {
                        Err(Reason::from(Cause::InputHold(
                            GapKind::TreeScope,
                            "the parts of the system cannot be joined: the rules do not yet read the evidence of \
                             each profile"
                                .to_owned(),
                        )))
                    } else {
                        Ok(graph)
                    }
                })
        }),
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
    let models = |graph: Graph| match tree {
        Some(tree) => {
            // A root declaration may add an edge or narrow a gap. A mount reads neither projection.
            let observed = match (reply, settings) {
                (Some(reply), Some(settings))
                    if !tree.mounts().is_empty() && !graph.trojan_horses().applied().is_empty() =>
                {
                    Graph::derive_for(reply, settings.clone(), needs, Default::default()).map(Some)
                }
                _ => Ok(None),
            };
            match observed {
                Ok(observed) => {
                    ModelTree::tree(tree, graph, observed, archkeel_eval::static_serving)
                }
                Err(reason) => Err(Box::new((graph, reason))),
            }
        }
        None if directories => {
            ModelTree::of_directories(contract, graph, archkeel_eval::static_serving(contract))
        }
        None => ModelTree::of(contract, graph, archkeel_eval::static_serving(contract)),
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
