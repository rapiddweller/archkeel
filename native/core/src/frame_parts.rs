// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Frame metadata and source locations. Only the report ruling writes a verdict.

use std::collections::BTreeMap;

use archkeel_contract::RuleKind;
use archkeel_facts::identity::{evidence_id, sha256_hex};
use archkeel_facts::request::Request;
use archkeel_model::Settings;
use archkeel_store::Ingested;
use serde::Serialize;
use serde_json::{Map, Value};

use super::collection_frame::{recorded_locations, ScopedCoverage};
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

#[derive(Serialize, schemars::JsonSchema)]
pub(crate) struct Parts {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) explorer: Vec<crate::explorer::ExplorerPart>,
    pub(super) measures: Option<archkeel_model::Measures>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) file_sizes: archkeel_facts::data::file_sizes::FileSizeInventory,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) topology: Option<crate::topology_projection::Topology>,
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
    pub(super) contract_digest: String,
    /// The gaps of the rules without a decision, each with its kind (AD-546).
    pub(super) gaps: Vec<crate::baseline_frame::GapRow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) baseline: Option<crate::baseline_frame::Part>,
    /// The parts of a system run (AD-616); `crate::system::join` writes it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) system: Option<SystemFrame<archkeel_report::Status>>,
    /// The system of the page of a part (E4): `engine_frame::write` takes it out for the page, so
    /// the frame does not carry it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(skip)]
    pub(super) part_of: Option<PartOf>,
}

/// The system of the page of one part (E4, #1451): the titles come from the system document.
#[derive(Serialize)]
pub(crate) struct PartOf {
    pub(crate) system: String,
    pub(crate) part: String,
    pub(crate) href: Option<String>,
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
#[derive(Serialize, schemars::JsonSchema)]
#[serde(untagged)]
pub(crate) enum Collect {
    Derived {
        request: Request,
        contract_files: BTreeMap<String, String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        target: Option<String>,
    },
}

#[derive(Serialize, schemars::JsonSchema)]
pub(super) struct CollectionGap {
    id: archkeel_facts::ids::FactId,
    kind: String,
    subjects: Vec<String>,
    reason: String,
    evidence: Vec<String>,
    /// The collector's free text beside the reason, not part of the gap key (AD-540).
    #[serde(skip_serializing_if = "Option::is_none")]
    detail: Option<String>,
}

/// Copy collector coverage gaps for display, without deciding which rules they affect.
pub(super) fn collection_gaps(reply: Option<&Ingested>) -> Vec<CollectionGap> {
    reply
        .into_iter()
        .flat_map(|reply| &reply.reply().facts.coverage.gaps)
        .map(|gap| CollectionGap {
            id: gap.id.clone(),
            kind: gap.kind().as_str().to_owned(),
            subjects: gap.subjects.clone(),
            reason: gap.title.clone(),
            evidence: gap
                .evidence_ids
                .iter()
                .map(|id| id.as_str().to_owned())
                .collect(),
            detail: gap.data.collector_message(),
        })
        .collect()
}

pub(super) fn collection_metadata(
    reply: Option<&Ingested>,
) -> (Vec<CollectionGap>, Option<archkeel_model::Measures>) {
    let measures = reply.and_then(|reply| archkeel_model::measure_facts(&reply.reply().facts));
    (collection_gaps(reply), measures)
}

#[derive(Serialize, schemars::JsonSchema)]
pub(super) struct Location {
    pub(super) path: String,
    pub(super) line: i64,
}

#[derive(Serialize, schemars::JsonSchema)]
pub(super) struct UnsupportedParts {
    pub(super) sections: BTreeMap<&'static str, String>,
    pub(super) report: Option<String>,
}

#[derive(Serialize, schemars::JsonSchema)]
pub(super) struct SelfTest {
    pub(super) contract: ContractCheck,
    pub(super) reply: ReplyCheck,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) collect: Option<Collect>,
}

#[derive(Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(super) enum ContractCheck {
    Rules(#[schemars(with = "BTreeMap<String, String>")] BTreeMap<String, RuleKind>),
    Missing(Vec<String>),
    Refused(String),
}

impl ContractCheck {
    pub(super) fn of(state: crate::contract::ContractState) -> Self {
        use crate::contract::ContractState;
        match state {
            ContractState::Parsed(rules) => Self::Rules(rules),
            ContractState::Missing(paths) => Self::Missing(paths),
            ContractState::Refused(message) | ContractState::Retired(message) => {
                Self::Refused(message)
            }
        }
    }
}

#[derive(Serialize, schemars::JsonSchema)]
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
    namespace: &str,
    path: &str,
    holds_budgets: bool,
) -> crate::hygiene::Found {
    let (usable, models) = engine.inputs();
    match documents {
        Some(documents) => crate::hygiene::check(
            documents,
            usable,
            models,
            namespace,
            sdk,
            path,
            holds_budgets,
        ),
        None => crate::hygiene::unread(usable),
    }
}

/// The parts of a run that no baseline can accept: a refused or absent reply, a contract that
/// the core could not read, a section or the report that no slice ports (AD-546).
pub(super) fn refusals(
    reply: &ReplyCheck,
    contract: &crate::contract::ContractState,
    sections: &BTreeMap<&'static str, String>,
    report: Option<&String>,
) -> Vec<String> {
    let mut found = Vec::new();
    match reply {
        ReplyCheck::Files(_) => {}
        ReplyCheck::Refused(why) | ReplyCheck::Absent(why) => found.push(format!("reply: {why}")),
    }
    match contract {
        crate::contract::ContractState::Parsed(_) => {}
        crate::contract::ContractState::Missing(paths) => {
            found.push(format!("inside contracts: {}", paths.join(", ")));
        }
        crate::contract::ContractState::Refused(why)
        | crate::contract::ContractState::Retired(why) => found.push(format!("contract: {why}")),
    }
    found.extend(
        sections
            .iter()
            .map(|(name, why)| format!("section {name}: {why}")),
    );
    found.extend(report.map(|why| format!("report: {why}")));
    found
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

/// The frame document and whether it names an unsupported or refused part.
pub(crate) struct Answered {
    pub(crate) frame: Map<String, Value>,
    pub(crate) outcome: RunOutcome,
    /// HTML belongs to the scan response only.
    pub(crate) html: Option<archkeel_report::HtmlPage>,
    pub(crate) names_a_gap: bool,
    /// The seconds of the phases (#659). `None` when a scan was refused, in whole or in a part of a
    /// system run. Not part of the frame.
    pub(crate) timings: Option<Phases>,
    /// The request asked for the timings: the core then writes one timings line on standard error.
    pub(crate) timings_asked: bool,
}

pub(crate) enum RunOutcome {
    Completed(Box<Verification>),
    Discovered,
    Refused,
    Failed,
}

pub(crate) const COMPLETED: &str = "completed";

/// Eval's verdict and scope, also used to decide the system.
pub(crate) struct Verification {
    pub(crate) status: archkeel_report::Status,
    pub(crate) scope: Result<(), String>,
    pub(crate) coverage: Vec<ScopedCoverage>,
    pub(crate) rule_rows: archkeel_report::RulePublication,
}

impl Verification {
    pub(super) fn of(
        ruling: &archkeel_report::Ruling,
        reply: Option<&Ingested>,
        collect: &Option<Collect>,
        part: Option<&str>,
    ) -> Self {
        let scope = match ruling.scope() {
            archkeel_report::RunScope::Complete => Ok(()),
            archkeel_report::RunScope::Open(reason) => Err(reason.to_string()),
        };
        let coverage = match (reply, collect) {
            (Some(reply), Some(Collect::Derived { request, .. })) => {
                vec![ScopedCoverage::of(reply, &request.snapshot, part)]
            }
            _ => Vec::new(),
        };
        Self {
            status: ruling.decided().status(),
            scope,
            coverage,
            rule_rows: archkeel_report::RulePublication::default(),
        }
    }
}

#[derive(Clone, Copy, serde::Deserialize, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RunMode {
    Verification,
    Discovery,
}

#[derive(Serialize, schemars::JsonSchema)]
#[serde(tag = "outcome", content = "reason", rename_all = "snake_case")]
pub(crate) enum RunStop {
    Refused(String),
    Failed(String),
}

#[derive(Serialize, schemars::JsonSchema)]
pub(crate) struct StoppedScan {
    #[schemars(extend("const" = "archkeel-core-frame-2"))]
    protocol: &'static str,
    engine: &'static str,
    mode: RunMode,
    #[serde(flatten)]
    stop: RunStop,
}

impl Answered {
    /// Bind an evaluated scan to Verification without changing eval's verdict.
    pub(crate) fn bind_verification(&mut self) -> Result<(), String> {
        let RunOutcome::Completed(verification) = &self.outcome else {
            return Ok(());
        };
        self.frame
            .insert("mode".to_owned(), serde_json::json!(RunMode::Verification));
        self.frame
            .insert("outcome".to_owned(), serde_json::json!(COMPLETED));
        self.frame.insert(
            "coverage".to_owned(),
            serde_json::to_value(&verification.coverage).map_err(|error| error.to_string())?,
        );
        Ok(())
    }

    /// Publish why a request stopped. No ruling is made for this result.
    pub(crate) fn stopped_scan(stop: RunStop, mode: RunMode, html: bool) -> Result<Self, String> {
        let outcome = match stop {
            RunStop::Refused(_) => RunOutcome::Refused,
            RunStop::Failed(_) => RunOutcome::Failed,
        };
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
        let html = html.then(|| archkeel_report::page(&frame));
        Ok(Self {
            frame,
            outcome,
            html,
            names_a_gap: true,
            timings: None,
            timings_asked: false,
        })
    }
}

#[path = "phase_timings.rs"]
mod phase_timings;
pub(crate) use phase_timings::Phases;

/// Copy validated evidence, including the root contract citation that the settings made.
pub(super) fn locations(
    reply: Option<&Ingested>,
    path: &str,
    bytes: &[u8],
    settings: &Settings,
) -> BTreeMap<String, Location> {
    let mut found = recorded_locations(reply);
    if let Some(cite) = settings.contract_evidence(&sha256_hex(bytes)) {
        if let Some(line) = [0, 1]
            .into_iter()
            .find(|line| evidence_id(path, *line, *line, 0) == cite)
        {
            found.insert(
                cite.to_owned(),
                Location {
                    path: path.to_owned(),
                    line,
                },
            );
        }
    }
    found
}

#[cfg(test)]
#[path = "phases_tests.rs"]
mod phases_tests;

#[cfg(test)]
#[path = "frame_parts_tests.rs"]
mod tests;

/// The part `system` of a frame (AD-616): `crate::system::join` writes it.
#[derive(Serialize, schemars::JsonSchema)]
#[schemars(rename = "SystemFrame")]
pub(crate) struct SystemFrame<Status> {
    /// The title of the system.
    pub(crate) title: String,
    /// The repository path of the system document.
    pub(crate) document: String,
    /// True if every part has complete scope, even when the display text explains an UNKNOWN rule.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) scope_complete: Option<bool>,
    /// Each part, in the order of the document.
    pub(crate) parts: Vec<PartRow<Status>>,
    /// What crosses between the parts, in the order of the document.
    pub(crate) interfaces: Vec<InterfaceRow>,
}

/// One interface between two parts of a system frame: a crossing that is no import.
#[derive(Serialize, schemars::JsonSchema)]
pub(crate) struct InterfaceRow {
    pub(crate) id: String,
    /// The id of the part that uses the interface.
    pub(crate) source: String,
    /// The id of the part that provides it.
    pub(crate) target: String,
    /// What crosses, in one line.
    pub(crate) title: String,
    /// The repository path of the schema of what crosses.
    pub(crate) schema: String,
    /// The declaration in the confirmed system contract.
    pub(crate) provenance: InterfaceProvenance,
}

/// Evidence that the system contract declares an interface.
#[derive(Serialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum InterfaceProvenance {
    Declared {
        document: String,
        contract_digest: String,
        declaration_id: String,
    },
}

/// One part of a system frame.
#[derive(Serialize, schemars::JsonSchema)]
#[schemars(rename = "PartRow")]
pub(crate) struct PartRow<Status> {
    pub(crate) id: String,
    pub(crate) title: String,
    /// The repository path of the configuration of the part.
    pub(crate) config: String,
    /// What the system document assigns to this part.
    pub(crate) responsibilities: Vec<String>,
    /// What the system document excludes from this part.
    pub(crate) forbidden_responsibilities: Vec<String>,
    /// What the part provides to the rest of the system.
    pub(crate) provides: Vec<String>,
    /// The profile of the collector that read the part, from its collection request.
    pub(crate) profile: Option<String>,
    pub(crate) status: Status,
    /// The ids of the rules of the part.
    pub(crate) rules: Vec<String>,
    /// The comparison inventory, when the part requests a Rust production build.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<archkeel_report::IndirectReport>")]
    pub(crate) rust_indirect_calls: Option<serde_json::Value>,
    /// The items that only another platform builds, listed and holding no rule (AD-2406).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<Vec<archkeel_facts::door::PlatformGap>>")]
    pub(crate) platform_coverage: Option<serde_json::Value>,
}
