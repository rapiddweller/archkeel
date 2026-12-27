// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The engine of one run: it keeps the contract and the reply and gives each request to the
//! module that answers it. Each request has a file of its own (`contract`, `ingest`, `rules`,
//! `sections`, `report`), so that the slices change different files.

use std::time::Duration;

use archkeel_admission::Ingested;
use archkeel_contract::Contract;
use archkeel_facts::reason::GapKind;
use archkeel_model::{
    Cause, Graph, Input, JoinRefusal, Model, Needs, ReachEvidence, Reason, Settings,
};
use archkeel_runner::PhaseClock;

use crate::contract::{ContractState, Usable};
use crate::ingest::ReplyState;
use crate::request::Request;
use archkeel_report::{Ruling, Section};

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
    others: Vec<(Ingested, Settings, Option<String>)>,
    part: Option<String>,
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
    Model(Box<Model>),
    Graph(Box<Graph>, Reason),
    Neither { graph: Reason, model: Reason },
}

impl Derived {
    /// The reply part of the model, or the reason that the run has none.
    fn graph(&self) -> Result<&Graph, Reason> {
        match self {
            Derived::Model(model) => Ok(model.graph()),
            Derived::Graph(graph, _) => Ok(graph.as_ref()),
            Derived::Neither { graph, .. } => Err(graph.clone()),
        }
    }

    /// The model of the contract (AD-385), or the reason that the run has none.
    fn models(&self) -> Result<&Model, Reason> {
        match self {
            Derived::Model(model) => Ok(model),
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
            Request::Contract(nodes) => Answer::Contract(self.take_contract(nodes)),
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
    pub(crate) fn add_part(&mut self, reply: Ingested, settings: Settings, part: Option<String>) {
        self.others.push((reply, settings, part));
        self.derived = None;
    }

    pub(crate) fn set_part(&mut self, part: Option<String>) {
        self.part = part;
        self.derived = None;
    }

    /// The replies and settings of the further parts of a system run, in the order that they were added.
    pub(crate) fn others(&self) -> &[(Ingested, Settings, Option<String>)] {
        &self.others
    }

    /// The ruling and section rows from one evaluation of the scan.
    pub(crate) fn rule(
        &mut self,
        mut inputs: crate::rules::CoreInputs<'_>,
        file_sizes: &archkeel_facts::data::file_sizes::FileSizeInventory,
        holds: crate::rules::Holds,
        keep_links: bool,
        sections: &[Section],
    ) -> Result<crate::rules::Ruled, String> {
        let (contract, derived) = self.derived();
        let models = derived.models();
        if contract.is_none() && inputs.contract.is_none() {
            let missing = Reason::MissingInput(Input::Contract);
            inputs.contract = Some((missing.to_string(), archkeel_model::gap_kind(&missing)));
        }
        if let Some(reason) = models.as_ref().err().filter(|reason| {
            inputs.rules.is_empty()
                && contract
                    .is_none_or(|root| !root.rules().iter().any(archkeel_contract::is_binding))
                && matches!(
                    reason,
                    Reason::NotComplete(Cause::InputHold(GapKind::ProducerNotVerified, _))
                )
        }) {
            inputs.rules.insert("producer".to_owned(), reason.clone());
        }
        crate::rules::ruling(
            contract.map(|root| (root, file_sizes)),
            models.as_ref().map(|models| *models),
            derived.graph(),
            inputs,
            holds,
            keep_links,
            sections,
        )
    }

    /// Install the contract tree that preparation validated for this scan.
    /// The revision of the installed contract tree, or `None` when none is installed.
    pub(crate) fn contract_revision(&self) -> Option<String> {
        self.contract
            .as_ref()
            .map(|contract| contract.revision.clone())
    }

    pub(crate) fn install_contract(&mut self, contract: Usable) -> ContractState {
        let state = contract.state();
        self.contract = Some(contract);
        self.derived = None;
        state
    }

    /// Load the supplied node files of a harness request, which does not start a collector.
    #[cfg(any(test, feature = "harness"))]
    pub(crate) fn take_contract(
        &mut self,
        nodes: std::collections::BTreeMap<String, Vec<u8>>,
    ) -> ContractState {
        let contract = crate::contract::load(nodes).and_then(|contract| {
            if let Some(reply) = self.reply() {
                let intent = contract.collection_intent();
                let producer = archkeel_runner::LanguagePrepared::language_of(reply);
                crate::capability::Capability::validate_support(producer, &intent, "")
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

    /// The validated reply of the run, when Admission accepted one.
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

    /// Populate the cached derivation if empty and return `(contract, derived, graph_join_time)`.
    fn derived_timed(
        &mut self,
        clock: Option<&PhaseClock>,
    ) -> (Option<&Contract>, &Derived, Duration) {
        let mut join_time = Duration::ZERO;
        let contract = self.contract.as_ref().map(|usable| &usable.root);
        let needs = self
            .contract
            .as_ref()
            .map(Usable::needs)
            .unwrap_or_default();
        let (reply, settings) = (&self.reply, &self.settings);
        let others = &self.others;
        let own_part = self.part.as_deref();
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
            let (derived, joined) =
                derive_model(contract, (inputs, others), own_part, &needs, clock);
            join_time = joined;
            derived
        });
        (contract, derived, join_time)
    }

    /// Derive the model once with an optional monotonic clock and return the time spent in
    /// `Graph::join` and the time of the whole derivation (zero when no clock is supplied).
    pub(crate) fn derive_timed(&mut self, clock: Option<&PhaseClock>) -> (Duration, Duration) {
        let deriving = clock.map(PhaseClock::peek);
        let join = self.derived_timed(clock).2;
        (join, PhaseClock::peek_elapsed(clock, deriving))
    }

    /// The contract and the derivation of the inputs. The derivation is made one time and kept
    /// until an input changes.
    fn derived(&mut self) -> (Option<&Contract>, &Derived) {
        let (contract, derived, _) = self.derived_timed(None);
        (contract, derived)
    }

    /// The usable contract and the model of the run, derived one time (AD-466).
    pub(crate) fn inputs(&mut self) -> (Option<&Usable>, Result<&Model, Reason>) {
        self.derived();
        (self.contract.as_ref(), self.models())
    }

    /// Read the model already derived for this run.
    pub(crate) fn models(&self) -> Result<&Model, Reason> {
        let missing = Reason::MissingInput(Input::Contract);
        self.derived.as_ref().map_or(Err(missing), Derived::models)
    }

    /// Validate the collector facts at the harness byte boundary too (AD-688).
    #[cfg(any(test, feature = "harness"))]
    pub(crate) fn validate_reply(reply: &[u8], inflate_limit: u64) -> Result<Ingested, String> {
        archkeel_admission::ingest_reply(reply, inflate_limit)
            .and_then(|ingested| archkeel_runner::check(ingested.facts()).map(|()| ingested))
    }

    /// Derive the model for the accepted commit and return only its availability.
    #[cfg(any(test, feature = "harness"))]
    pub(crate) fn require_model(
        reply: Ingested,
        settings: Settings,
        nodes: std::collections::BTreeMap<String, Vec<u8>>,
    ) -> Result<(), Reason> {
        let mut engine = Self {
            reply: Some(reply),
            settings: Some(settings),
            ..Self::default()
        };
        engine.take_contract(nodes);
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
    &'a [(Ingested, Settings, Option<String>)],
);

/// Derive the reply part, then the models when the run has a contract: one model for each
/// contract of a tree (AD-385). Returns the derived state and the duration of `Graph::join`
/// (zero when `others` is empty or `clock` is `None`).
fn derive_model(
    contract: Option<&Contract>,
    ((reply, settings), others): Inputs<'_>,
    own_part: Option<&str>,
    needs: &Needs,
    clock: Option<&PhaseClock>,
) -> (Derived, Duration) {
    let mut join_time = Duration::ZERO;
    let graph = match (reply, settings) {
        (Some(reply), Some(settings)) => derive_part(reply, settings, contract, needs, own_part)
            .and_then(|own| {
                if others.is_empty() {
                    return Ok(own);
                }
                let mut graphs = vec![own];
                for (reply, settings, id) in others {
                    graphs.push(derive_part(
                        reply,
                        settings,
                        contract,
                        needs,
                        id.as_deref(),
                    )?);
                }
                let joining = clock.map(PhaseClock::now);
                let joined = Graph::join(graphs);
                join_time = PhaseClock::elapsed(clock, joining);
                joined.map_err(|refusal| {
                    let text =
                        join_refusal_text(&refusal, (reply, settings), others, contract, needs);
                    Reason::from(Cause::InputHold(
                        GapKind::TreeScope,
                        format!("the parts of the system cannot be joined: {text}"),
                    ))
                })
            }),
        (None, _) => Err(Reason::MissingInput(Input::Reply)),
        (_, None) => Err(Reason::MissingInput(Input::Settings)),
    };
    let Some(contract) = contract else {
        let model = Reason::MissingInput(Input::Contract);
        let derived = match graph {
            Ok(graph) => Derived::Graph(Box::new(graph), model),
            Err(graph) => Derived::Neither { graph, model },
        };
        return (derived, join_time);
    };
    let models = |graph: Graph| {
        Model::of_directories(contract, graph, archkeel_eval::static_serving(contract))
    };
    let derived = match graph.map(models) {
        Ok(Ok(models)) => Derived::Model(Box::new(models)),
        Ok(Err(refused)) => {
            let (graph, model) = *refused;
            Derived::Graph(Box::new(graph), model)
        }
        Err(graph) => Derived::Neither {
            model: graph.clone(),
            graph,
        },
    };
    (derived, join_time)
}

fn derive_part(
    reply: &Ingested,
    settings: &Settings,
    contract: Option<&Contract>,
    needs: &Needs,
    part: Option<&str>,
) -> Result<Graph, Reason> {
    let reach = contract
        .and_then(|contract| contract.declarations().as_ref())
        .map(|declarations| declarations.trojan_horse_reach())
        .filter(|entries| !entries.is_empty())
        .map(|entries| {
            archkeel_eval::decide_reach(entries, &ReachEvidence::of(reply.facts()), settings)
        })
        .unwrap_or_default();
    let graph = Graph::derive_for(reply, settings.clone(), needs, reach)?;
    Ok(match part {
        Some(id) => graph.with_part(id),
        None => graph,
    })
}

fn join_refusal_text<'a>(
    refusal: &JoinRefusal,
    first: (&'a Ingested, &'a Settings),
    others: &'a [(Ingested, Settings, Option<String>)],
    contract: Option<&Contract>,
    needs: &Needs,
) -> String {
    // The part indices of the refusal are no name: say which parts hold the module.
    let JoinRefusal::DuplicateModule { module, .. } = refusal else {
        return format!("{refusal:?}");
    };
    let parts = std::iter::once(first).chain(others.iter().map(|(r, s, _)| (r, s)));
    let holders: Vec<String> = parts
        .filter(|(reply, settings)| {
            derive_part(reply, settings, contract, needs, None)
                .is_ok_and(|graph| graph.module_rows().any(|(_, row)| row.name() == module))
        })
        .map(|(_, settings)| {
            format!(
                "namespace {:?} with scan roots {:?}",
                settings.namespaces(),
                settings.roots().unwrap_or_default()
            )
        })
        .collect();
    format!(
        "DuplicateModule: the module {module:?} is held by {} parts: {}",
        holders.len(),
        holders.join("; ")
    )
}

#[cfg(test)]
#[path = "../tests/unit/engine_tests.rs"]
pub(crate) mod tests;

#[cfg(test)]
#[path = "../tests/unit/import_level_tests.rs"]
pub(crate) mod import_level;
