// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Navigation evidence from the embedded rust-analyzer library (AD-4412). It links a written call
//! to the scanned definitions that rust-analyzer names. It never sets a compiler or written-target
//! binding: rustc receipts stay the only compiler evidence.

mod graph;
mod query;

use std::collections::BTreeMap;

use archkeel_facts::envelope::{CollectionState, SourceCallCandidate};
use archkeel_facts::nested::{NavigationBinding, NavigationTrust};
use archkeel_facts::request::RustRequest;
use archkeel_facts::{CallFact, CommonData};
use archkeel_source::SourceTree;
use archkeel_wire::worker;
use serde::{Deserialize, Serialize};

use crate::builder::Builder;
use crate::call_sources::Endpoint;
use crate::calls::withdraw_written_target;
use crate::tree::Module;
use crate::workspace::Workspace;

use self::query::Answer;

/// The analyzer and its exact pin in `Cargo.toml`: a test keeps both equal.
pub(crate) const PRODUCER: &str = "rust-analyzer 0.0.372";

/// The memory budget of the worker process. The ArchKeel engine needs about 1.1 GB.
pub const NAVIGATION_MEMORY_BYTES: usize = 4 << 30;

const NO_LIBRARY: &str =
    "rust-analyzer has no standard library sources: calls on its types stay unresolved";

/// The reply of the analyzer for one plan: the message from the worker process.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Worked {
    /// `core`, `alloc` and `std` were loaded.
    library: bool,
    answers: Vec<Answer>,
}

/// Why a written call has no navigation candidate, or why it has several.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Outcome {
    NoDefinition,
    OutsideScan,
    NotScannedDefinition,
    Several,
}

impl Outcome {
    /// `None` when rust-analyzer named exactly one definition and it is a scanned function.
    fn of(scanned: usize, local: usize, outside: usize) -> Option<Self> {
        match (scanned, local, outside) {
            (0, 0, 0) => Some(Self::NoDefinition),
            (0, 0, _) => Some(Self::OutsideScan),
            (0, _, _) => Some(Self::NotScannedDefinition),
            (1, 1, 0) => None,
            _ => Some(Self::Several),
        }
    }

    /// No answer is not a contradiction. One other scanned function is a candidate, and Report
    /// sees the conflict. These outcomes leave no declaration that Report could compare.
    fn contradicts_written_path(self) -> bool {
        match self {
            Self::NoDefinition => false,
            Self::OutsideScan | Self::NotScannedDefinition | Self::Several => true,
        }
    }

    fn reason(self) -> &'static str {
        match self {
            Self::NoDefinition => "no definition",
            Self::OutsideScan => "definition outside the scanned files",
            Self::NotScannedDefinition => "definition is not one scanned function",
            Self::Several => "several definitions",
        }
    }
}

impl Builder {
    /// Add one candidate for each scanned definition that rust-analyzer names at a written call
    /// without a compiler binding, and name the outcome in the reason of each other such call.
    /// A failure of the analyzer is a limitation of the navigation, never a gap of the scope.
    pub(crate) fn analyzer_navigation(
        &mut self,
        request: &RustRequest,
        workspace: &Workspace,
        modules: &[Module],
        scanned: BTreeMap<String, Result<String, String>>,
        source: &mut SourceTree,
    ) {
        let Some(analyzer) = &request.resolver.analyzer else {
            return;
        };
        let plan = graph::plan(
            workspace,
            modules,
            scanned,
            source,
            (&request.source.root, analyzer.library.as_deref()),
            &mut self.navigation_limitations,
        );
        let worked = plan.and_then(|plan| match analyzer.worker.as_deref() {
            Some(command) => worker::run(command, &plan),
            None => analyze(&plan),
        });
        self.navigation_state = Some(self.measure_navigation(worked));
    }

    fn measure_navigation(&mut self, worked: Result<Worked, String>) -> CollectionState {
        let mut worked = match worked {
            Ok(worked) => worked,
            Err(cause) => {
                self.navigation_limitations
                    .push(format!("Rust navigation failed: {cause}"));
                return CollectionState::Partial;
            }
        };
        if !worked.library {
            self.navigation_limitations.push(NO_LIBRARY.to_owned());
        }
        let (mut calls, expected) = self.written_call_index();
        // Keep collisions poisoned through the entire indexing pass, including a third record.
        calls.retain(|_, row| row.is_some());
        let indexed = calls.len();
        if indexed < expected {
            self.navigation_limitations.push(format!(
                "{PRODUCER} cannot distinguish {} written calls without unique locations",
                expected - indexed
            ));
        }
        let anchors = self.definition_anchors();
        let mut candidates = Vec::new();
        let mut outcomes = Vec::new();
        // Process a site only after all of its answers are known.
        worked.answers.sort_unstable_by(|a, b| a.site.cmp(&b.site));
        let mut examined = 0;
        let mut repeated = 0;
        for group in worked.answers.chunk_by(|a, b| a.site == b.site) {
            let Some(Some(row)) = calls.remove(&group[0].site) else {
                continue;
            };
            let [answer] = group else {
                repeated += 1;
                continue;
            };
            examined += 1;
            let found: Vec<&Endpoint> = answer
                .local
                .iter()
                .filter_map(|((file, line, column), name)| {
                    anchors
                        .get(&(file.as_str(), *line, *column, name.as_str()))?
                        .as_ref()
                })
                .collect();
            let outcome = Outcome::of(found.len(), answer.local.len(), answer.outside);
            // One candidate reads as a unique link. Next to definitions that a candidate cannot
            // name, the call keeps only its reason, so the ambiguity stays visible.
            if outcome.is_none() || found.len() > 1 {
                candidates.extend(found.into_iter().map(|target| self.candidate(row, target)));
            }
            if let Some(outcome) = outcome {
                outcomes.push((row, outcome));
            }
        }
        drop(anchors);
        if repeated > 0 {
            self.navigation_limitations.push(format!(
                "{PRODUCER} returned multiple answers for {repeated} written call sites"
            ));
        }
        if let Some((file, line, column)) = calls.keys().next() {
            self.navigation_limitations.push(format!(
                "{PRODUCER} did not examine {} written call sites; first: {file}:{line}:{column}",
                calls.len()
            ));
        }
        for (row, outcome) in outcomes {
            if outcome.contradicts_written_path() {
                withdraw_written_target(&mut self.calls[row]);
            }
            let CallFact::Calls(data) = &mut self.calls[row].data else {
                continue;
            };
            let known = data.reason.take().unwrap_or_default();
            let tail = format!("{PRODUCER}: {}", outcome.reason());
            data.reason = Some(if known.is_empty() {
                tail
            } else {
                format!("{known}; {tail}")
            });
        }
        candidates
            .sort_by(|a, b| (&a.call_id, &a.declaration_id).cmp(&(&b.call_id, &b.declaration_id)));
        candidates.dedup_by(|a, b| a.call_id == b.call_id && a.declaration_id == b.declaration_id);
        self.navigation = candidates;
        // An unresolved answer still examines the site. Extra answers never cover a missing one.
        if examined == expected && self.navigation_limitations.is_empty() {
            CollectionState::Complete
        } else {
            CollectionState::Partial
        }
    }

    /// The written call records without a compiler binding, by the place of their first evidence.
    fn written_call_index(&self) -> (BTreeMap<query::Place, Option<usize>>, usize) {
        let mut expected = 0;
        let mut index = BTreeMap::new();
        for (row, record) in self.calls.iter().enumerate() {
            let CallFact::Calls(data) = &record.data else {
                continue;
            };
            if data.compiler_target.is_some() {
                continue;
            }
            expected += 1;
            let place = record
                .evidence_ids
                .first()
                .and_then(|id| self.evidence.get(id.as_str()));
            if let Some(place) = place {
                index
                    .entry((place.file.clone(), place.line, place.column))
                    .and_modify(|entry| *entry = None)
                    .or_insert(Some(row));
            }
        }
        (index, expected)
    }

    fn candidate(&self, row: usize, target: &Endpoint) -> SourceCallCandidate {
        let record = &self.calls[row];
        let data = record.payload().data();
        SourceCallCandidate {
            source_module: data.source_module.as_str().to_owned(),
            target_module: target.module.as_str().to_owned(),
            target: target.qualified.clone(),
            expression: data.expression.clone(),
            call_evidence: record.evidence_ids[0].clone(),
            declaration_evidence: target.evidence.clone(),
            call_id: record.fact_id().clone(),
            declaration_id: target.id.clone(),
            binding: NavigationBinding::Analyzer {
                producer: PRODUCER.to_owned(),
            },
            trust: NavigationTrust::Linked,
        }
    }
}

/// Load the plan into rust-analyzer and ask it for each written call name.
fn analyze(plan: &graph::Plan) -> Result<Worked, String> {
    let loaded = graph::load(plan)?;
    let answers = query::answers(&loaded)?;
    Ok(Worked {
        library: loaded.library,
        answers,
    })
}

/// The worker process of the analyzer: a JSON plan in, a JSON `Result` of the answers out.
pub fn navigation_worker(input: &[u8]) -> Vec<u8> {
    let worked = serde_json::from_slice::<graph::Plan>(input)
        .map_err(|why| format!("cannot read the plan: {why}"))
        .and_then(|plan| analyze(&plan));
    serde_json::to_vec(&worked).unwrap_or_default()
}

#[cfg(test)]
#[path = "../tests/unit/analyzer_tests.rs"]
mod tests;
