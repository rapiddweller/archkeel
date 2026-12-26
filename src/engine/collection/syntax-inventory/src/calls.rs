// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Join the answers of a call resolver to the written calls and declarations of a part. The join
//! compares exact source places. It reads no name and resolves nothing itself.
use super::symbols::Inventory;
use archkeel_facts::data::CallData;
use archkeel_facts::envelope::{Evidence, SourceCallCandidate};
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName};
use archkeel_facts::nested::{NavigationBinding, NavigationTrust};
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::{Area, Status};
use archkeel_facts::{CallFact, Record};
use std::collections::BTreeMap;
use std::ops::Range;

/// A file and a byte offset in it.
pub type Place = (String, usize);

/// What a call resolver found in the sources of one collection.
pub struct CallAnswers {
    /// The resolver with its version and its other inputs.
    pub producer: String,
    /// Each answer by the place after the written callee.
    pub calls: BTreeMap<Place, CallAnswer>,
    /// What limits the answers of this run.
    pub limitations: Vec<String>,
}

/// The answer for one written call.
pub struct CallAnswer {
    /// The place of the declared name, if the resolver found one in the given sources.
    pub target: Option<Place>,
    /// Why the call has this target, or why it has none.
    pub reason: &'static str,
}

const NO_RESOLVER: &str = "no call resolver ran";
const NO_ANSWER: &str = "the call resolver gave no answer";
const UNPUBLISHED: &str = "the target is no published declaration of this part";

/// A written call, kept until the resolver has read every file.
pub(super) struct Pending {
    pub(super) path: String,
    pub(super) module: String,
    pub(super) name: String,
    /// The offset after the written callee.
    pub(super) end: usize,
    pub(super) site: Range<usize>,
    pub(super) evidence: Evidence,
    /// The published caller: its id and qualified name.
    pub(super) caller: Option<(FactId, String)>,
}

/// A published declaration that a call can name. A class stands for its implicit constructor.
pub(super) struct Callable {
    pub(super) id: FactId,
    pub(super) module: String,
    pub(super) qualified: String,
    pub(super) evidence: EvidenceId,
}

impl Inventory {
    /// Publish each written call of the part, with a link if its answer names a callable of the part.
    pub(super) fn link_calls(&mut self, answers: Option<&CallAnswers>) {
        for call in std::mem::take(&mut self.pending) {
            let place = (call.path.clone(), call.end);
            let answer = answers.and_then(|found| found.calls.get(&place));
            let target = answer.and_then(|found| found.target.as_ref());
            let callable = target.and_then(|place| self.callables.get(place));
            let reason = match (answers, answer) {
                (None, _) => NO_RESOLVER,
                (_, None) => NO_ANSWER,
                (_, Some(_)) if target.is_some() && callable.is_none() => UNPUBLISHED,
                (_, Some(found)) => found.reason,
            };
            let record = record(&call, reason);
            if let Some((callable, found)) = callable.zip(answers) {
                self.links.push(SourceCallCandidate {
                    source_module: call.module,
                    target_module: callable.module.clone(),
                    target: callable.qualified.clone(),
                    expression: call.name,
                    call_evidence: call.evidence.id.clone(),
                    declaration_evidence: callable.evidence.clone(),
                    call_id: record.fact_id().clone(),
                    declaration_id: callable.id.clone(),
                    binding: NavigationBinding::Analyzer {
                        producer: found.producer.clone(),
                    },
                    trust: NavigationTrust::Linked,
                });
            }
            super::evidence::cite(&mut self.evidence, call.evidence);
            self.calls.get_or_insert_default().push(record);
        }
    }
}

/// The call record. A call in a published function, method or constructor names it. Any other call
/// belongs to its module.
fn record(call: &Pending, reason: &str) -> Record<CallFact> {
    let caller = call.caller.as_ref();
    let scope = caller.map_or(&call.module, |(_, name)| name).to_owned();
    let mut data = CallData::new(
        call.name.clone(),
        (ModuleName::new(&call.module), scope.clone()),
        Status::Unresolved,
        Vec::new(),
    );
    data.source_file = Some(call.path.clone());
    data.source_definition_id =
        caller.map_or(Nullable::Absent, |(id, _)| Nullable::Value(id.clone()));
    data.reason = Some(reason.to_owned());
    let number = |n| Part::Number(i64::try_from(n).unwrap_or(i64::MAX));
    let place = [
        Part::Text(&call.path),
        number(call.site.start),
        number(call.site.end),
    ];
    Record::fact(
        FactId::new(stable_id("CALL", &place)),
        Area::Source,
        format!("Unresolved call to {}", call.name),
        vec![scope],
        vec![call.evidence.id.clone()],
        CallFact::Calls(data),
    )
}
