// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Frame metadata and source locations. Only the report ruling writes a verdict.

use std::collections::BTreeMap;

use archkeel_admission::Ingested;
use archkeel_contract::RuleKind;
use archkeel_facts::request::Request;
use serde::Serialize;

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
    pub(super) file_sizes: BTreeMap<String, PublishedFileSizes>,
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

#[derive(Serialize, ::schemars::JsonSchema)]
pub(super) struct PublishedFileSizes {
    pub(super) max_lines: u64,
    pub(super) unit: archkeel_contract::Unit,
    #[serde(flatten)]
    pub(super) measured: archkeel_facts::data::file_sizes::FileSizes,
}

pub(super) fn published_file_sizes(
    contract: Option<&crate::contract::Usable>,
    sizes: &archkeel_facts::data::file_sizes::FileSizeInventory,
) -> BTreeMap<String, PublishedFileSizes> {
    contract
        .into_iter()
        .flat_map(|contract| contract.root.rules())
        .filter_map(|rule| {
            let archkeel_contract::Rule::Limit(rule) = rule else {
                return None;
            };
            let id = rule.head().id().as_text();
            sizes.get(id).map(|measured| {
                (
                    id.to_owned(),
                    PublishedFileSizes {
                        max_lines: *rule.max(),
                        unit: *rule.unit(),
                        measured: measured.clone(),
                    },
                )
            })
        })
        .collect()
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
    pub(super) fn project(failure: archkeel_runner::ProjectFailure) -> Self {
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
    NoSingleProject,
    ParseWorkLimit,
    Unsupported,
}

impl From<archkeel_runner::RefusalKind> for StopKind {
    fn from(kind: archkeel_runner::RefusalKind) -> Self {
        use archkeel_runner::RefusalKind;
        match kind {
            RefusalKind::NoSingleProject => Self::NoSingleProject,
            RefusalKind::ParseWork => Self::ParseWorkLimit,
            RefusalKind::Project
            | RefusalKind::Unsupported
            | RefusalKind::Contract
            | RefusalKind::GitHeadUnavailable => Self::Unsupported,
        }
    }
}

pub(crate) use crate::phase_timings::Phases;

#[cfg(test)]
#[path = "../tests/unit/phases_tests.rs"]
mod phases_tests;
