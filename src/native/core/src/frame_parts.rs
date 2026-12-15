// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Frame metadata and source locations. Only the report ruling writes a verdict.

use std::collections::BTreeMap;

use archkeel_contract::RuleKind;
use archkeel_facts::request::Request;
use archkeel_store::Ingested;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::section_rows::SectionRow;

/// The code digest of this build: the digest of each native collector of the same source. It is
/// public text, so it detects a stale build and proves no producer (AD-390).
pub(crate) const CODE_DIGEST: &str = env!("ARCHKEEL_CODE_DIGEST");
/// The engine of a frame: the core and its code digest. A build with the test feature `harness`
/// says so after the digest (#1095); the digest itself is the same.
#[cfg(not(feature = "harness"))]
pub(super) const ENGINE: &str = concat!("archkeel-core ", env!("ARCHKEEL_CODE_DIGEST"));
#[cfg(feature = "harness")]
pub(super) const ENGINE: &str = concat!("archkeel-core ", env!("ARCHKEEL_CODE_DIGEST"), "+harness");

#[derive(Serialize, ::schemars::JsonSchema)]
pub(crate) struct Parts {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) explorer: Vec<archkeel_report::ExplorerPart>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) connectors: Vec<crate::connectors::Connector>,
    pub(super) measures: Option<archkeel_model::Measures>,
    /// `NOT_MEASURED` when the run joins several parts: the measures of one part do not state the system.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) measures_state: Option<&'static str>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) file_sizes: archkeel_facts::data::file_sizes::FileSizeInventory,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) topology: Option<archkeel_report::Topology>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) explain: Option<archkeel_report::Explain>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) rule_rationales: BTreeMap<String, String>,
    pub(super) engine: &'static str,
    pub(super) sections: BTreeMap<&'static str, Vec<SectionRow>>,
    pub(super) unsupported: UnsupportedParts,
    pub(super) self_test: SelfTest,
    pub(super) locations: BTreeMap<String, Location>,
    pub(super) collection_gaps: Vec<CollectionGap>,
    /// Identity 1 of 3, the input FILE: the SHA-256 of the root node file (or the system document) that the shell sent.
    /// The shell binds the frame to that file by it. It does not change when a child node file changes.
    pub(super) contract_digest: String,
    /// Identity 2 of 3, the architecture: the `ContractRevision` digest of the COMPLETE contract tree that the run
    /// evaluated (every node file path and content). The verification names the contract by it. It does not cover the
    /// layout file. Identity 3 is the layout revision, the placement in Studio: the Writer joins it to this one as
    /// `tree:layout`, and the frame does not carry it.
    pub(super) contract_revision: String,
    /// The gaps of the rules without a decision, each with its kind (AD-546).
    pub(super) gaps: Vec<crate::gap_rows::GapRow>,
}

/// The rows of each section, as rows of the envelope or an error that names the bad row.
pub(crate) fn typed_rows(
    rows: BTreeMap<&'static str, Vec<serde_json::Value>>,
) -> Result<BTreeMap<&'static str, Vec<SectionRow>>, String> {
    rows.into_iter()
        .map(|(name, found)| {
            found
                .into_iter()
                .map(|row| {
                    serde_json::from_value(row).map_err(|error| format!("section {name}: {error}"))
                })
                .collect::<Result<Vec<_>, _>>()
                .map(|found| (name, found))
        })
        .collect()
}

/// The `collect` part of the self-test of a scan (AD-406): the request that the core derived and
/// the digest of each contract file, or the reason that the collector did not run.
#[derive(Serialize, ::schemars::JsonSchema)]
#[serde(untagged)]
pub(crate) enum Collect {
    Derived {
        request: Request,
        contract_files: BTreeMap<String, String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        target: Option<String>,
    },
}

#[derive(Serialize, ::schemars::JsonSchema)]
pub(super) struct CollectionGap {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) part: Option<String>,
    id: archkeel_facts::ids::FactId,
    kind: String,
    subjects: Vec<String>,
    reason: String,
    evidence: Vec<String>,
    /// The collector's free text beside the reason, not part of the gap key (AD-540).
    #[serde(skip_serializing_if = "Option::is_none")]
    detail: Option<String>,
}

impl CollectionGap {
    pub(super) fn project(failure: archkeel_collect::ProjectFailure) -> Self {
        use archkeel_facts::identity::{stable_id, Part};
        let key = stable_id(
            "COVERAGE",
            &[
                Part::Text(&failure.id),
                Part::Text(&failure.manifest),
                Part::Text(&failure.reason),
            ],
        );
        Self {
            id: archkeel_facts::ids::FactId::new(key),
            part: Some(failure.id),
            kind: "project_gap".into(),
            reason: format!("{}: {}", failure.manifest, failure.reason),
            subjects: vec![failure.manifest],
            evidence: Vec::new(),
            detail: None,
        }
    }
}

/// Copy collector coverage gaps for display, without deciding which rules they affect.
pub(super) fn collection_gaps(reply: Option<&Ingested>) -> Vec<CollectionGap> {
    reply
        .into_iter()
        .flat_map(|reply| &reply.facts().coverage.gaps)
        .map(|gap| CollectionGap {
            part: None,
            id: gap.fact_id().clone(),
            kind: gap.kind().as_str().to_owned(),
            subjects: gap.subjects.clone(),
            reason: gap.title.clone(),
            evidence: gap
                .evidence_ids
                .iter()
                .map(|id| id.as_str().to_owned())
                .collect(),
            detail: gap.payload().collector_message(),
        })
        .collect()
}

pub(super) fn collection_metadata(
    reply: Option<&Ingested>,
) -> (Vec<CollectionGap>, Option<archkeel_model::Measures>) {
    let measures = reply.and_then(|reply| archkeel_model::measure_facts(reply.facts()));
    (collection_gaps(reply), measures)
}

#[derive(Default, PartialEq, Eq, Serialize, ::schemars::JsonSchema)]
pub(super) struct Location {
    pub(super) path: String,
    pub(super) line: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) end_line: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) column: Option<i64>,
}

#[derive(Serialize, ::schemars::JsonSchema)]
pub(super) struct UnsupportedParts {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(skip)]
    pub(super) rules: Option<archkeel_report::RuleReasons>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) parts: BTreeMap<String, String>,
    pub(super) sections: BTreeMap<&'static str, String>,
    pub(super) report: Option<String>,
}

#[derive(Serialize, ::schemars::JsonSchema)]
pub(super) struct SelfTest {
    pub(super) contract: ContractCheck,
    /// The directories that the root `scan.exclude` took out of the node walk, and how many node files it skipped.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) node_walk: Option<crate::contract::NodeWalk>,
    pub(super) reply: ReplyCheck,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) collect: Option<Collect>,
    /// The `collect` part of each further part of a system run, tagged by part.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) parts: Vec<PartCollect>,
}

/// The request that the core derived for one part of a system run and the digest of each of its contract files.
#[derive(Serialize, ::schemars::JsonSchema)]
pub(crate) struct PartCollect {
    pub(crate) part: String,
    pub(crate) collect: Collect,
}

#[derive(Serialize, ::schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(super) enum ContractCheck {
    Rules(#[schemars(with = "BTreeMap<String, String>")] BTreeMap<String, RuleKind>),
    Refused(String),
}

impl ContractCheck {
    pub(super) fn of(state: crate::contract::ContractState) -> Self {
        use crate::contract::ContractState;
        match state {
            ContractState::Parsed(rules) => Self::Rules(rules),
            ContractState::Refused(message) => Self::Refused(message),
        }
    }
}

#[derive(Serialize, ::schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(super) enum ReplyCheck {
    Files(usize),
    Refused(String),
    #[cfg_attr(
        not(any(test, feature = "harness")),
        expect(dead_code, reason = "only the harness can omit a collector reply")
    )]
    Absent(String),
}

/// The hygiene of the run (AD-466): the checks of the documents that a scan request read, or the
/// one named row of a request without documents.
pub(super) fn hygiene_of(
    engine: &mut crate::engine::Engine,
    (documents, sdk): (Option<&crate::provenance::Documents>, &[String]),
    namespaces: &[String],
    path: &str,
) -> crate::hygiene::Found {
    let (usable, models) = engine.inputs();
    match documents {
        Some(documents) => crate::hygiene::check(documents, usable, models, namespaces, sdk, path),
        None => crate::hygiene::unread(usable),
    }
}

pub(super) fn report_check(
    engine: &mut crate::engine::Engine,
    requested: bool,
) -> Result<(), String> {
    match engine.answer(crate::request::Request::Report) {
        _ if !requested => Ok(()),
        crate::engine::Answer::Report(reason) => Err(reason.to_string()),
        other => Err(format!("unexpected answer {other:?}")),
    }
}

/// Keep the large Discovery projection typed until the response is written.
#[derive(Serialize)]
#[serde(untagged)]
pub(crate) enum Frame {
    Document(Map<String, Value>),
    Discovery(Box<super::collection_frame::Discovered>),
}

#[cfg(test)]
impl Frame {
    pub(crate) fn json(&self) -> Value {
        serde_json::to_value(self).expect("serializable frame")
    }
}

/// The frame document and whether it names an unsupported or refused part.
pub(crate) struct Answered {
    pub(crate) frame: Frame,
    /// HTML belongs to the scan response only.
    pub(crate) names_a_gap: bool,
    /// The seconds of the phases (#659). `None` when a scan was refused, in whole or in a part of a
    /// system run. Not part of the frame.
    pub(crate) timings: Option<Phases>,
    /// The request asked for the timings: the core then writes one timings line on standard error.
    pub(crate) timings_asked: bool,
}

pub(crate) const COMPLETED: &str = "completed";

#[derive(Clone, Copy, ::serde::Deserialize, Serialize, ::schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RunMode {
    Verification,
    Discovery,
}

#[derive(Serialize, ::schemars::JsonSchema)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub(crate) enum RunStop {
    Refused {
        reason: String,
        refusal_kind: StopKind,
    },
    Failed {
        reason: String,
    },
}

#[derive(Serialize, ::schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "Kind")]
pub(crate) enum StopKind {
    ParseWorkLimit,
    Unsupported,
}

impl From<archkeel_collect::RefusalKind> for StopKind {
    fn from(kind: archkeel_collect::RefusalKind) -> Self {
        use archkeel_collect::RefusalKind;
        match kind {
            RefusalKind::ParseWork => Self::ParseWorkLimit,
            RefusalKind::Project | RefusalKind::Unsupported | RefusalKind::Contract => {
                Self::Unsupported
            }
        }
    }
}

#[derive(Serialize, ::schemars::JsonSchema)]
pub(crate) struct StoppedScan {
    #[schemars(extend("const" = "archkeel-core-frame-2"))]
    protocol: &'static str,
    engine: &'static str,
    mode: RunMode,
    #[serde(flatten)]
    stop: RunStop,
}

impl Answered {
    /// Publish why a request stopped. No ruling is made for this result.
    pub(crate) fn stopped_scan(stop: RunStop, mode: RunMode) -> Result<Self, String> {
        let frame = serde_json::to_value(StoppedScan {
            protocol: "archkeel-core-frame-2",
            engine: ENGINE,
            mode,
            stop,
        })
        .map_err(|error| error.to_string())?;
        let Value::Object(frame) = frame else {
            return Err("the stopped scan did not produce a frame object".to_owned());
        };
        Ok(Self {
            frame: Frame::Document(frame),
            names_a_gap: true,
            timings: None,
            timings_asked: false,
        })
    }
}

#[path = "phase_timings.rs"]
mod phase_timings;
pub(crate) use phase_timings::Phases;

#[cfg(test)]
#[path = "phases_tests.rs"]
mod phases_tests;

#[cfg(test)]
#[path = "frame_parts_tests.rs"]
mod tests;
