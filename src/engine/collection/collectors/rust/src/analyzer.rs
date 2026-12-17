// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Navigation evidence from the embedded rust-analyzer library (AD-4412). It links a written call
//! to the scanned definitions that rust-analyzer names. It never sets a compiler or written-target
//! binding: rustc receipts stay the only compiler evidence.

mod graph;
mod query;
mod worker;

use std::collections::{BTreeMap, BTreeSet};

use archkeel_facts::envelope::SourceCallCandidate;
use archkeel_facts::nested::{NavigationBinding, NavigationTrust};
use archkeel_facts::request::RustRequest;
use archkeel_facts::{CallFact, CommonData};
use archkeel_source::SourceTree;

use crate::builder::Builder;
use crate::call_sources::Endpoint;
use crate::crates::Workspace;
use crate::tree::Module;

use self::worker::Worked;

/// The analyzer and its exact pin in `Cargo.toml`: a test keeps both equal.
pub(crate) const PRODUCER: &str = "rust-analyzer 0.0.372";

/// The memory budget of the worker process. The ArchKeel engine needs about 1.1 GB.
pub const NAVIGATION_MEMORY_BYTES: usize = 4 << 30;

const NO_LIBRARY: &str =
    "rust-analyzer has no standard library sources: calls on its types stay unresolved";

/// Why a written call has no navigation candidate, or why it has several.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Outcome {
    Shadowable,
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

    fn reason(self) -> &'static str {
        match self {
            Self::Shadowable => "an unexpanded macro can add a shadowing item",
            Self::NoDefinition => "no definition",
            Self::OutsideScan => "definition outside the scanned files",
            Self::NotScannedDefinition => "definition is not one scanned function",
            Self::Several => "several definitions",
        }
    }
}

/// The inputs that the analyzer reads besides the walk.
pub(crate) struct Inputs<'a> {
    workspace: &'a Workspace,
    modules: &'a [Module],
    root: &'a str,
    library: Option<&'a str>,
    worker: Option<&'a [String]>,
}

impl<'a> Inputs<'a> {
    /// The inputs when the request selected the analyzer, or `None`.
    pub(crate) fn selected(
        request: &'a RustRequest,
        workspace: &'a Workspace,
        modules: &'a [Module],
    ) -> Option<Self> {
        let analyzer = request.resolver.analyzer.as_ref()?;
        Some(Self {
            workspace,
            modules,
            root: &request.source.root,
            library: analyzer.library.as_deref(),
            worker: analyzer.worker.as_deref(),
        })
    }
}

impl Builder {
    pub(crate) fn record_shadowable_calls(
        &mut self,
        local: &crate::derive_imports::Local<'_>,
        unexpanded: &BTreeSet<&[String]>,
    ) {
        let module = local.module;
        for call in module.scan.call_sites() {
            let Some(first) = call.path.first() else {
                continue;
            };
            if !unexpanded.contains(call.scope.as_slice())
                || matches!(first.as_str(), "self" | "Self" | "super" | "crate")
                || local.binding(&call.scope, first).is_some()
                || module.scan.has_function(&call.scope, first)
                || module.scan.has_exact_item(&call.scope, first)
            {
                continue;
            }
            self.shadowable_calls
                .insert((module.rel.clone(), call.site.line, call.site.column));
        }
    }

    /// Add one candidate for each scanned definition that rust-analyzer names at a written call
    /// without a compiler binding, and name the outcome in the reason of each other such call.
    /// A failure of the analyzer is a limitation of the navigation, never a gap of the scope.
    pub(crate) fn analyzer_navigation(&mut self, inputs: &Inputs<'_>, source: &mut SourceTree) {
        let plan = graph::plan(
            inputs.workspace,
            inputs.modules,
            source,
            (inputs.root, inputs.library),
            &mut self.navigation_limitations,
        );
        let worked = match inputs.worker {
            Some(command) => worker::run(command, &plan),
            None => analyze(&plan),
        };
        match worked {
            Ok(worked) => {
                if !worked.library {
                    self.navigation_limitations.push(NO_LIBRARY.to_owned());
                }
                self.link(&worked.answers);
            }
            Err(cause) => self
                .navigation_limitations
                .push(format!("Rust navigation failed: {cause}")),
        }
    }

    fn link(&mut self, answers: &[query::Answer]) {
        let calls = self.written_call_index();
        let anchors = self.definition_anchors();
        let mut candidates = Vec::new();
        let mut outcomes = Vec::new();
        for answer in answers {
            let Some(&row) = calls.get(&answer.site) else {
                continue;
            };
            if self.shadowable_calls.contains(&answer.site) {
                outcomes.push((row, Outcome::Shadowable));
                continue;
            }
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
        for (row, outcome) in outcomes {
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
    }

    /// The written call records without a compiler binding, by the place of their first evidence.
    fn written_call_index(&self) -> BTreeMap<query::Place, usize> {
        let mut index = BTreeMap::new();
        for (row, record) in self.calls.iter().enumerate() {
            let CallFact::Calls(data) = &record.data else {
                continue;
            };
            let place = record
                .evidence_ids
                .first()
                .and_then(|id| self.evidence.get(id.as_str()));
            if let (None, Some(place)) = (&data.compiler_target, place) {
                index.insert((place.file.clone(), place.line, place.column), row);
            }
        }
        index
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
