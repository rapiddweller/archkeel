// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The typed view of the frame that the page reads (AD-496). The page copies these fields and
//! decides nothing. A field that is absent or has another shape reads as empty: the page then
//! shows less, never a wrong claim.

use std::collections::BTreeMap;

use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::Value;

use crate::head::{RuleVerdict, Status};

/// A row of the frame that the page reads: a struct of public fields that reads as empty.
macro_rules! row {
    ($vis:vis, $($name:ident { $($field:ident: $kind:ty),* $(,)? })*) => {$(
        #[derive(Clone, Debug, Default, Deserialize)]
        #[serde(default)]
        $vis struct $name { $($vis $field: $kind),* }
    )*};
}

row! {
    pub(super),
    Location { path: String, line: i64, evidence_id: String }
    Detail { source: String, target: Option<String>, cause: String, evidence: Vec<String>, possible: bool, members: Vec<String> }
    Component { id: String, name: String, parent: Option<String>, part: Option<String>, packages: Vec<String>, layer: Option<String>, public: Vec<String>, responsibilities: Vec<String>, forbidden_responsibilities: Vec<String>, planned_public: Vec<String>, provenance: Vec<String> }
    SystemPart { id: String, title: String, responsibilities: Vec<String>, forbidden_responsibilities: Vec<String>, provides: Vec<String>, rules: Vec<String> }
    Module { name: String, path: String, component: Option<String>, language: String, part: Option<String>, fact_id: Option<String>, evidence_id: Option<String> }
    EdgeFact { id: String, part: Option<String>, evidence_ids: Vec<String> }
    Edge { id: String, source: String, target: String, resolution: String, count: usize, evidence: Vec<Location>, evidence_total: usize, rules: Vec<String>, part: Option<String>, target_file: Option<String>, facts: Vec<EdgeFact>, facts_truncated: bool, origin_facts: Option<Vec<EdgeFact>>, origin_facts_complete: Option<bool> }
    ExplorerImport { id: String, source_module: String, target_module: String, resolution: String, evidence_class: String, inferred_receiver: bool, evidence_ids: Vec<String> }
    ExplorerPart { part: Option<String>, imports: Option<Vec<ExplorerImport>> }
    Totals { components: usize, modules: usize, component_edges: usize, requires: usize, layers: usize }
    Require { source: String, target: String, imports: usize, rationale: String, through: Vec<String> }
    LayerOrder { rule: String, layers: Vec<String>, part: Option<String> }
    Topology { complete: bool, total: Totals, components: Vec<Component>, modules: Vec<Module>, edges: Vec<Edge>, component_edges: Vec<Edge>, requires: Vec<Require>, layers: Vec<LayerOrder> }
    Shape { direction: String, source: Vec<String>, target: Vec<String> }
    Step { from: String, to: String, from_component: Option<String>, to_component: Option<String>, evidence: Vec<String>, evidence_total: usize, possible: bool }
    CyclePath { index: usize, members: Vec<String>, path: Vec<Step>, steps_total: usize, truncated: bool, possible: bool }
    Cycles { total: usize, items: Vec<CyclePath> }
    Pair { source: String, target: String }
    RuleHolds { kind: String, pairs: Vec<Pair>, total: usize, unnamed_imports: usize }
    CollectionGap { kind: String, subjects: Vec<String>, reason: String, evidence: Vec<String>, detail: Option<String> }
    WindowSite { path: String }
    WindowApproval { premise_id: String, approved_by: String }
    Window { id: String, cause: String, action: String, file: Option<String>, line: Option<i64>, runtime_site: Option<WindowSite>, approval: Option<WindowApproval>, evidence: Vec<String> }
    Holds { rules: BTreeMap<String, RuleHolds> }
    Interface { id: String, source: String, target: String, title: String, schema: String }
    PremiseRow { kind: String, subject: String }
    ReachRow { user_code: bool }
    Note { code: String, text: String }
    Explain { rules: BTreeMap<String, Shape>, cycles: BTreeMap<String, Cycles>, holds: Holds }
}

pub(super) fn module_key(part: Option<&str>, name: &str) -> String {
    part.map_or_else(
        || name.to_owned(),
        |part| serde_json::json!([part, name]).to_string(),
    )
}

impl Module {
    pub(super) fn key(&self) -> String {
        module_key(self.part.as_deref(), &self.name)
    }
}

/// What names the run: the snapshot, the bound contract and the core.
#[derive(Clone, Debug, Default)]
pub(super) struct Identity {
    pub(super) git_head: String,
    pub(super) contract_digest: String,
    pub(super) contract_files: BTreeMap<String, String>,
    pub(super) engine: String,
}

/// The system of the page of a part (E4): an input of the page that the frame does not carry.
#[derive(Clone, Debug, Deserialize)]
pub(super) struct PartOf {
    pub(super) system: String,
    pub(super) part: String,
    pub(super) href: Option<String>,
}

/// The parts of the frame that the page shows.
#[derive(Clone, Debug, Default)]
pub(super) struct Frame {
    /// The status of the run, or `None` when the frame states none (`unavailable`).
    pub(super) status: Option<Status>,
    /// Each rule row: its kind and its verdict.
    pub(super) rules: BTreeMap<String, (String, RuleVerdict)>,
    pub(super) rule_rationales: BTreeMap<String, String>,
    pub(super) details: BTreeMap<String, Vec<Detail>>,
    pub(super) locations: BTreeMap<String, Location>,
    pub(super) topology: Option<Topology>,
    pub(super) explorer: Option<Vec<ExplorerPart>>,
    /// What crosses between the parts of a system: a crossing that is no import.
    pub(super) interfaces: Vec<Interface>,
    pub(super) system_parts: Vec<SystemPart>,
    /// The title of the system of a system frame, empty for the run of one configuration.
    pub(super) system_title: String,
    pub(super) rule_parts: BTreeMap<String, String>,
    /// The system that this page is a part of, when the request names one (E4).
    pub(super) part_of: Option<PartOf>,
    pub(super) explain: Explain,
    pub(super) head: String,
    pub(super) explained: BTreeMap<String, String>,
    /// The named gaps of the run that are no rule of the contract: an id and its reason.
    pub(super) named: BTreeMap<String, String>,
    pub(super) collection_gaps: Vec<CollectionGap>,
    pub(super) windows: BTreeMap<String, Vec<Window>>,
    /// The identity of the run: the digests of the contract, its files and the core.
    pub(super) identity: Identity,
    /// Why the run is not decided: the refusal or the scope text of the frame.
    pub(super) cause: String,
    /// The baseline of the request: its state and the number of accepted UNKNOWN entries (AD-546).
    pub(super) baseline: Option<(String, u64)>,
    /// The rule rows that the baseline accepts. Each stays UNKNOWN (AD-546).
    pub(super) accepted: std::collections::BTreeSet<String>,
    /// The assumption that the collector states for its proofs (AD-540), or empty.
    pub(super) premise: String,
    pub(super) excluded_sources: Vec<String>,
    /// The call counts of the core (#1327), or `None` when it did not measure.
    pub(super) calls: Option<Calls>,
    /// Each PASS rule that rests on a premise of the contract, with its premises (AD-664, #1549).
    pub(super) premises: BTreeMap<String, Vec<PremiseRow>>,
    /// Findings that do not change the verdict.
    pub(super) notes: Vec<Note>,
    /// The premises of the run in words for the page (#1549), or `None`.
    pub(super) assuming: Option<String>,
}

/// The call counts that the page shows: the classes of `Measures` of the model.
#[derive(Clone, Debug, Deserialize)]
pub(super) struct Calls {
    pub(super) calls_total: u64,
    pub(super) calls_resolved: u64,
    pub(super) calls_partial: u64,
    pub(super) calls_builtin: u64,
    pub(super) calls_external: u64,
    pub(super) calls_unresolved: u64,
}

fn field<T: DeserializeOwned + Default>(frame: &Value, key: &str) -> T {
    serde_json::from_value(frame[key].clone()).unwrap_or_default()
}

impl Frame {
    pub(super) fn of(frame: &Value) -> Frame {
        let head = frame["self_test"]["collect"]["request"]["snapshot"]["git_head"]
            .as_str()
            .unwrap_or_default()
            .chars()
            .take(9)
            .collect();
        let text = |value: &Value| value.as_str().map(str::to_owned);
        let cause = text(&frame["reason"])
            .or_else(|| text(&frame["self_test"]["collect"]["refused"]))
            .or_else(|| text(&frame["unsupported"]["rules"]))
            .or_else(|| text(&frame["scope"]))
            .unwrap_or_default();
        let identity = Identity {
            git_head: frame["self_test"]["collect"]["request"]["snapshot"]["git_head"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
            contract_digest: text(&frame["contract_digest"]).unwrap_or_default(),
            contract_files: serde_json::from_value(
                frame["self_test"]["collect"]["contract_files"].clone(),
            )
            .unwrap_or_default(),
            engine: text(&frame["engine"])
                .unwrap_or_default()
                .trim_start_matches("archkeel-core ")
                .to_owned(),
        };
        let premises: BTreeMap<String, Vec<PremiseRow>> = field(frame, "premises");
        let system_parts: Vec<SystemPart> = field(&frame["system"], "parts");
        let reaches: Vec<ReachRow> = field(frame, "trojan_horse_reach");
        let used: Option<Vec<_>> = premises
            .values()
            .flatten()
            .map(|row| {
                archkeel_model::of_kind_word(&row.kind).map(|kind| (kind, row.subject.as_str()))
            })
            .collect();
        let assuming = used.and_then(|used| {
            archkeel_model::premise_words(
                reaches.iter().filter(|row| !row.user_code).count(),
                &used,
            )
        });
        Frame {
            identity,
            explained: field(frame, "explained"),
            collection_gaps: field(frame, "collection_gaps"),
            windows: field(frame, "windows"),
            named: serde_json::from_value(frame["unsupported"]["rules"].clone())
                .unwrap_or_default(),
            cause,
            premise: text(&frame["premise"]).unwrap_or_default(),
            excluded_sources: field(frame, "excluded_sources"),
            calls: serde_json::from_value(frame["measures"].clone()).ok(),
            premises,
            notes: field(frame, "notes"),
            assuming,
            status: serde_json::from_value(frame["status"].clone()).ok(),
            rules: field(frame, "rules"),
            rule_rationales: field(frame, "rule_rationales"),
            details: field(frame, "details"),
            locations: field(frame, "locations"),
            topology: serde_json::from_value(frame["topology"].clone()).ok(),
            explorer: serde_json::from_value(frame["explorer"].clone()).ok(),
            explain: field(frame, "explain"),
            interfaces: field(&frame["system"], "interfaces"),
            rule_parts: system_parts
                .iter()
                .flat_map(|part| {
                    part.rules
                        .iter()
                        .cloned()
                        .map(move |rule| (rule, part.id.clone()))
                })
                .collect(),
            system_parts,
            system_title: frame["system"]["title"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
            part_of: serde_json::from_value(frame["part_of"].clone()).ok(),
            accepted: field(&frame["baseline"], "accepted_rules"),
            baseline: frame["baseline"]["state"].as_str().map(|state| {
                let accepted = frame["baseline"]["accepted_unknowns"].as_u64();
                (state.to_owned(), accepted.unwrap_or_default())
            }),
            head,
        }
    }

    /// The number of rules with this verdict.
    pub(super) fn rules_with(&self, verdict: RuleVerdict) -> usize {
        self.rules.values().filter(|row| row.1 == verdict).count()
    }

    /// The file and line of an evidence id, as `path:line`.
    pub(super) fn place(&self, evidence: &str) -> Option<String> {
        let at = self.locations.get(evidence)?;
        Some(if at.line > 0 {
            format!("{}:{}", at.path, at.line)
        } else {
            at.path.clone()
        })
    }
}
