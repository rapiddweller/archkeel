// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The published verification result: one place that counts and groups the verdicts of a run.
//!
//! CLI, CI summary, MCP and Studio read this key of the frame. None of them counts or decides.
//! Today's frame keys stay as they are; this module adds the key `verification`, built only from
//! what the run already holds (`rules`, `details`, `rule_holds`, `explained`, `unknown_kinds`,
//! `premises`, `gaps`, `collection_gaps`, `coverage[].snapshot`, `scope`, `mode`).
//!
//! `verification` (object; absent in a refusal, a technical failure or a discovery: those frames
//! carry `outcome` and `mode`, and never a verdict):
//!
//! | field | JSON type | today |
//! |---|---|---|
//! | `kind` | `"current"` | NEW. Always `current` here: `historical` is set by a reader that opens a stored frame, and a discovery has no `verification` |
//! | `mode` | `"verification"` | copy of the frame key `mode` |
//! | `status` | `"PASS"`, `"CONDITIONAL_PASS"`, `"UNKNOWN"` or `"FAIL"` | copy of the frame key `status` |
//! | `scope` | string (`"complete"` or the reason) | copy of the frame key `scope` |
//! | `revision` | `{git_head: string or null, dirty: boolean, contract_revision: string}` | NEW grouping of `coverage[].snapshot` and `contract_revision` (the digest of every node file) |
//! | `counts` | `{PASS, CONDITIONAL_PASS, UNKNOWN, FAIL}`, each an integer | NEW: rules by verdict |
//! | `findings_count`, `gaps_count` | integer | NEW; the two are never summed |
//! | `findings` | array of Finding | NEW grouping of `details` (proven violations only) |
//! | `gaps` | array of Gap | NEW grouping of `gaps` and `collection_gaps` |
//! | `unknown` | array of Unknown | NEW grouping of `unknown_kinds`, `explained` and `rule_holds` |
//! | `premises` | array of Premise | NEW flat list of `premises` |
//! | `assumption` | string or null | copy of the frame key `premise`: the one assumption of the collector |
//! | `excluded_sources` | array of string | copy of the frame key `excluded_sources` |
//! | `gap_groups` | array of `{kind, count, causes: [{cause, count, example_reason, example_locations, guidance}]}` | NEW: the collection gaps by kind, then by cause (the reason up to its first colon), largest first |
//! | `missing_packages` | `{count, packages: [{name, count}], guidance}` or null | NEW: the unresolved imports of bare package names, by package |
//! | `windows` | array of `{rule, id, cause, diagnosis, action, locations, approval, open}` | NEW grouping of the frame key `windows`; `approval` is `{premise_id, decided_by, authored_by, approved_by, pattern_id}` or null; `open` is true without an approval |
//! | `window_rules` | array of `{rule, windows, open, patterns: [{pattern_id, accepted, expected}]}` | NEW: the windows of each rule, counted, with the approval patterns of the frame key `window_patterns` |
//! | `rules` | array of `{id, kind, status, rationale}` | NEW: every rule with its verdict, sorted by id; `rationale` is the text of the frame key `rule_rationales` (the `rationale` of the contract rule), null when the rule states none |
//!
//! Finding: `id` (string, the violation id), `rule` (string), `status` (`"FAIL"`),
//! `source_component` and `target_component` (string or null), `source` (string, the module),
//! `target` (string or null), `cause` (string), `evidence` (array of evidence ids),
//! `locations` (array of `{path: string, line: integer, column: integer, end_line: integer}`,
//! resolved from the frame key `locations`), `origin` (the evidence origin word),
//! `rationale` (string or null, as in `rules`), `guidance` (string or null; the `first_action` of the audit row of the finding's window, null where the rule kind gives none today), `from_declared_reach` (boolean), `declared_by` (array of declaration ids, from `fail_from_declared_reach`), `members` (array of string or null, the sorted members of a cycle), `path` (array of Step; empty without a cycle or a chain).
//!
//! Step: `{from, to, imports, evidence, locations, possible, declared: [{source, target, declaration}]}`; `declared` comes from `explain.cycles`.
//!
//! Gap (a coverage or contract gap, never a violation): `id` (string), `source`
//! (`"collection"` or `"contract"`), `kind` (the gap kind word), `rule` (string or null),
//! `reason` (string), `action` (string or null, the guidance that a gap row already has),
//! `detail` (string or null, the collector's free text), `locations` (as in Finding).
//!
//! Unknown (one per UNKNOWN rule): `rule`, `why` (`scope_incomplete`, `no_receipt`, `undecided`,
//! `ownership_blocker` or `no_decided_rule`), `missing` (string, the text of `explained`),
//! `holds` (array of `{kind, reason, gap_ids}`), `guidance` (string or null; the `first_action` of the first audit row of the rule).
//!
//! Premise (one per premise of a PASS or CONDITIONAL_PASS rule): `rule`, `kind`, `subject`,
//! `premise_id` (string or null), `decided_by`, `authored_by`, `approved_by` (string or null,
//! from the approval that the premise carries).

use std::collections::BTreeMap;

use archkeel_eval::Conformity;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::assumed::Premise;
use crate::rule_publication::RulePublication;
use crate::violation_detail::ViolationDetail;
use archkeel_eval::RunScope;

#[derive(Debug, Default, Deserialize)]
struct Parts {
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    contract_revision: Option<String>,
    #[serde(default)]
    locations: BTreeMap<String, Place>,
    #[serde(default)]
    gaps: Vec<ContractGap>,
    #[serde(default)]
    collection_gaps: Vec<CollectionGap>,
    #[serde(default)]
    coverage: Vec<Coverage>,
    #[serde(default)]
    explain: Option<ExplainPart>,
    #[serde(default)]
    rule_rationales: BTreeMap<String, String>,
}

#[derive(Debug, Default, Deserialize)]
struct ExplainPart {
    #[serde(default)]
    audit: Option<AuditPart>,
    #[serde(default)]
    cycles: BTreeMap<String, CyclesPart>,
}

#[derive(Debug, Default, Deserialize)]
struct CyclesPart {
    #[serde(default)]
    items: Vec<CycleItem>,
}

#[derive(Debug, Deserialize)]
struct CycleItem {
    id: String,
    #[serde(default)]
    path: Vec<CycleStepPart>,
}

#[derive(Debug, Deserialize)]
struct CycleStepPart {
    #[serde(default)]
    declared: Vec<DeclaredEdge>,
}

/// One possible import that a declaration supplies to a step of a cycle.
#[derive(Clone, Debug, Deserialize, Serialize, schemars::JsonSchema)]
struct DeclaredEdge {
    source: String,
    target: String,
    declaration: String,
}

#[derive(Debug, Default, Deserialize)]
struct AuditPart {
    #[serde(default)]
    pages: Vec<Vec<AuditRow>>,
}

/// The row of the rule-blocker audit that already carries the first action to take.
#[derive(Debug, Deserialize)]
struct AuditRow {
    rule: String,
    #[serde(default)]
    id: Option<String>,
    first_action: String,
}

#[derive(Debug, Deserialize)]
struct Place {
    path: String,
    line: i64,
    #[serde(default)]
    end_line: Option<i64>,
    #[serde(default)]
    column: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct ContractGap {
    kind: String,
    subject: String,
    reason: String,
    #[serde(default)]
    action: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CollectionGap {
    id: String,
    kind: String,
    reason: String,
    #[serde(default)]
    detail: Option<String>,
    #[serde(default)]
    evidence: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct Coverage {
    snapshot: Snapshot,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct Snapshot {
    #[serde(default)]
    git_head: Option<String>,
    #[serde(default)]
    dirty: bool,
}

#[derive(Serialize, schemars::JsonSchema)]
struct Revision {
    git_head: Option<String>,
    dirty: bool,
    contract_revision: Option<String>,
}

#[derive(Default, Serialize, schemars::JsonSchema)]
struct Counts {
    #[serde(rename = "PASS")]
    pass: usize,
    #[serde(rename = "CONDITIONAL_PASS")]
    conditional_pass: usize,
    #[serde(rename = "UNKNOWN")]
    unknown: usize,
    #[serde(rename = "FAIL")]
    fail: usize,
}

#[derive(Serialize, schemars::JsonSchema)]
struct Located {
    path: String,
    line: i64,
    column: Option<i64>,
    end_line: Option<i64>,
}

#[derive(Serialize, schemars::JsonSchema)]
struct Finding {
    id: Option<String>,
    rule: String,
    status: Conformity,
    source_component: Option<String>,
    target_component: Option<String>,
    source: String,
    target: Option<String>,
    cause: String,
    evidence: Vec<String>,
    locations: Vec<Located>,
    origin: Value,
    guidance: Option<String>,
    rationale: Option<String>,
    from_declared_reach: bool,
    declared_by: Vec<String>,
    members: Option<Vec<String>>,
    path: Vec<Step>,
}

/// One step of the closed path of a cycle or of a chain, with the evidence of its first import.
#[derive(Serialize, schemars::JsonSchema)]
struct Step {
    from: String,
    to: String,
    imports: usize,
    evidence: Vec<String>,
    locations: Vec<Located>,
    possible: bool,
    declared: Vec<DeclaredEdge>,
}

#[derive(Serialize, schemars::JsonSchema)]
struct Gap {
    id: String,
    source: &'static str,
    kind: String,
    rule: Option<String>,
    reason: String,
    action: Option<String>,
    detail: Option<String>,
    locations: Vec<Located>,
}

#[derive(Serialize, schemars::JsonSchema)]
struct Unknown {
    rule: String,
    why: Option<Value>,
    missing: Option<String>,
    holds: Vec<Value>,
    guidance: Option<String>,
    rationale: Option<String>,
}

#[derive(Serialize, schemars::JsonSchema)]
struct PremiseRow {
    rule: String,
    kind: String,
    subject: String,
    premise_id: Option<String>,
    decided_by: Option<Value>,
    authored_by: Option<Value>,
    approved_by: Option<String>,
}

/// The published result of one verification run (the key `verification` of the frame).
#[derive(Serialize, schemars::JsonSchema)]
pub struct Verification {
    kind: &'static str,
    mode: String,
    status: Conformity,
    scope: Value,
    revision: Revision,
    counts: Counts,
    findings_count: usize,
    gaps_count: usize,
    findings: Vec<Finding>,
    gaps: Vec<Gap>,
    unknown: Vec<Unknown>,
    premises: Vec<PremiseRow>,
    assumption: Option<String>,
    excluded_sources: Vec<String>,
    rules: Vec<RuleRow>,
    gap_groups: Vec<GapGroup>,
    missing_packages: Option<MissingPackages>,
    windows: Vec<WindowRow>,
    window_rules: Vec<WindowRule>,
}

/// What the ruling hands over beside the parts of the core.
#[derive(Clone, Copy)]
pub(crate) struct Run<'a> {
    pub(crate) status: Conformity,
    pub(crate) scope: &'a RunScope,
    pub(crate) publication: &'a RulePublication,
    pub(crate) assumption: Option<&'a str>,
    pub(crate) excluded_sources: &'a [String],
}

#[derive(Serialize, schemars::JsonSchema)]
struct RuleRow {
    id: String,
    kind: String,
    status: Conformity,
    rationale: Option<String>,
}

impl Verification {
    /// Count and group what the ruling and the parts of the core already hold. Nothing runs again.
    pub(crate) fn of(run: &Run<'_>, parts: &Map<String, Value>) -> Option<Self> {
        let Run {
            status,
            scope,
            publication,
            assumption,
            excluded_sources,
        } = *run;
        let parts: Parts = serde_json::from_value(Value::Object(parts.clone())).ok()?;
        let mode = parts
            .mode
            .clone()
            .unwrap_or_else(|| "verification".to_owned());
        if mode != "verification" {
            return None;
        }
        let audit: Vec<&AuditRow> = parts
            .explain
            .iter()
            .filter_map(|explain| explain.audit.as_ref())
            .flat_map(|audit| audit.pages.iter().flatten())
            .collect();
        let mut counts = Counts::default();
        for (_, verdict) in publication.rules.values() {
            match verdict {
                Conformity::Pass => counts.pass += 1,
                Conformity::ConditionalPass => counts.conditional_pass += 1,
                Conformity::Unknown => counts.unknown += 1,
                Conformity::Fail => counts.fail += 1,
            }
        }
        let declared = publication.premises.fail_from_declared_reach();
        let findings: Vec<Finding> = publication
            .details
            .iter()
            .flat_map(|(rule, rows)| rows.iter().map(move |row| (rule, row)))
            .map(|(rule, row)| {
                finding(
                    rule,
                    row,
                    Lookups {
                        rationales: &parts.rule_rationales,
                        places: &parts.locations,
                        declared,
                        audit: &audit,
                        cycles: parts.explain.as_ref().map_or(&NO_CYCLES, |e| &e.cycles),
                    },
                )
            })
            .collect();
        let gaps = gap_rows(&parts);
        let unknown = unknown_rows(publication, &audit, &parts.rule_rationales);
        let snapshot = parts
            .coverage
            .first()
            .map(|row| row.snapshot.clone())
            .unwrap_or_default();
        Some(Self {
            kind: "current",
            mode,
            status,
            scope: serde_json::to_value(scope).unwrap_or(Value::Null),
            revision: Revision {
                git_head: snapshot.git_head,
                dirty: snapshot.dirty,
                contract_revision: parts.contract_revision.clone(),
            },
            counts,
            findings_count: findings.len(),
            gaps_count: gaps.len(),
            windows: window_rows(publication, &parts.locations),
            window_rules: window_rules(publication),
            gap_groups: gap_groups(&parts),
            missing_packages: missing_packages(&parts),
            findings,
            gaps,
            unknown,
            premises: premises(publication.premises.by_rule()),
            assumption: assumption.map(str::to_owned),
            excluded_sources: excluded_sources.to_vec(),
            rules: publication
                .rules
                .iter()
                .map(|(id, (kind, verdict))| RuleRow {
                    id: id.clone(),
                    kind: kind.clone(),
                    status: *verdict,
                    rationale: parts.rule_rationales.get(id).cloned(),
                })
                .collect(),
        })
    }
}

/// What a finding looks up beside its own row.
struct Lookups<'a> {
    rationales: &'a BTreeMap<String, String>,
    places: &'a BTreeMap<String, Place>,
    declared: &'a BTreeMap<String, Vec<String>>,
    audit: &'a [&'a AuditRow],
    cycles: &'a BTreeMap<String, CyclesPart>,
}

impl Located {
    fn of(place: &Place) -> Self {
        Self {
            path: place.path.clone(),
            line: place.line,
            column: place.column,
            end_line: place.end_line,
        }
    }
}

fn finding(rule: &str, row: &ViolationDetail, lookups: Lookups<'_>) -> Finding {
    let Lookups {
        rationales,
        places,
        declared,
        audit,
        cycles,
    } = lookups;
    let (source_component, target_component) = row.components();
    let (source, target) = row.ends();
    Finding {
        id: row.id().map(str::to_owned),
        rule: rule.to_owned(),
        status: Conformity::Fail,
        source_component: source_component.map(str::to_owned),
        target_component: target_component.map(str::to_owned),
        source: source.to_owned(),
        target: target.map(str::to_owned),
        cause: row.cause().to_owned(),
        evidence: row.evidence().to_vec(),
        locations: row
            .evidence()
            .iter()
            .filter_map(|id| places.get(id))
            .map(Located::of)
            .collect(),
        origin: row.origin(),
        guidance: row.window_id().and_then(|window| {
            audit
                .iter()
                .find(|row| row.id.as_deref() == Some(window))
                .map(|row| row.first_action.clone())
        }),
        rationale: rationales.get(rule).cloned(),
        from_declared_reach: declared.contains_key(rule),
        declared_by: declared.get(rule).cloned().unwrap_or_default(),
        members: row.members().map(<[String]>::to_vec),
        path: row
            .steps()
            .iter()
            .enumerate()
            .map(|(at, step)| {
                let (from, to, imports, evidence, possible) = step.parts();
                let declared = cycles
                    .get(rule)
                    .zip(row.id())
                    .and_then(|(part, id)| part.items.iter().find(|item| item.id == id))
                    .and_then(|item| item.path.get(at))
                    .map(|part| part.declared.clone())
                    .unwrap_or_default();
                Step {
                    from: from.to_owned(),
                    to: to.to_owned(),
                    imports,
                    evidence: evidence.to_vec(),
                    locations: evidence
                        .iter()
                        .filter_map(|id| places.get(id))
                        .map(Located::of)
                        .collect(),
                    possible,
                    declared,
                }
            })
            .collect(),
    }
}

fn premises(by_rule: &BTreeMap<String, Vec<Premise>>) -> Vec<PremiseRow> {
    by_rule
        .iter()
        .flat_map(|(rule, rows)| rows.iter().map(move |row| (rule, row)))
        .map(|(rule, row)| {
            let approval = row.approval.as_ref();
            PremiseRow {
                rule: rule.clone(),
                kind: row.kind.clone(),
                subject: row.subject.clone(),
                premise_id: approval.map(|a| a.premise_id.clone()),
                decided_by: approval.and_then(|a| serde_json::to_value(a.decided_by).ok()),
                authored_by: approval.and_then(|a| serde_json::to_value(a.authored_by).ok()),
                approved_by: approval.map(|a| a.approved_by.clone()),
            }
        })
        .collect()
}

fn gap_rows(parts: &Parts) -> Vec<Gap> {
    let mut gaps: Vec<Gap> = parts
        .gaps
        .iter()
        .map(|gap| Gap {
            id: gap.subject.clone(),
            source: "contract",
            kind: gap.kind.clone(),
            rule: None,
            reason: gap.reason.clone(),
            action: gap.action.clone(),
            detail: None,
            locations: Vec::new(),
        })
        .collect();
    gaps.extend(parts.collection_gaps.iter().map(|gap| {
        Gap {
            id: gap.id.clone(),
            source: "collection",
            kind: gap.kind.clone(),
            rule: None,
            reason: gap.reason.clone(),
            action: None,
            detail: gap.detail.clone(),
            locations: gap
                .evidence
                .iter()
                .filter_map(|id| parts.locations.get(id))
                .map(Located::of)
                .collect(),
        }
    }));
    gaps
}

fn unknown_rows(
    publication: &RulePublication,
    audit: &[&AuditRow],
    rationales: &BTreeMap<String, String>,
) -> Vec<Unknown> {
    publication
        .rules
        .iter()
        .filter(|(_, (_, verdict))| *verdict == Conformity::Unknown)
        .map(|(rule, _)| Unknown {
            rule: rule.clone(),
            why: publication
                .unknown_kinds
                .get(rule)
                .and_then(|why| serde_json::to_value(why).ok()),
            missing: publication.explained.get(rule).cloned(),
            holds: publication
                .rule_holds
                .get(rule)
                .into_iter()
                .flatten()
                .filter_map(|hold| serde_json::to_value(hold).ok())
                .collect(),
            guidance: audit
                .iter()
                .find(|row| &row.rule == rule)
                .map(|row| row.first_action.clone()),
            rationale: rationales.get(rule).cloned(),
        })
        .collect()
}

/// The collection gaps of one kind, by cause. The cause is the reason up to its first colon.
#[derive(Serialize, schemars::JsonSchema)]
struct GapGroup {
    kind: String,
    count: usize,
    causes: Vec<GapCause>,
}

#[derive(Serialize, schemars::JsonSchema)]
struct GapCause {
    cause: String,
    count: usize,
    example_reason: String,
    example_locations: Vec<Located>,
    guidance: Option<String>,
}

/// The imports of packages that the scan did not find installed, by package name.
#[derive(Serialize, schemars::JsonSchema)]
struct MissingPackages {
    count: usize,
    packages: Vec<PackageCount>,
    guidance: &'static str,
}

#[derive(Serialize, schemars::JsonSchema)]
struct PackageCount {
    name: String,
    count: usize,
}

const NOT_FOUND: &str = "project_module_not_found";
const UNRESOLVED: &str = "Unresolved module: ";
const NOT_FOUND_GUIDANCE: &str =
    "generate or build the module before the scan, or leave out the files that import it.";
const NOT_INSTALLED_GUIDANCE: &str = "if they are not installed, install them (your package manager) and run again; or leave out the files that import them.";

fn cause_of(reason: &str) -> &str {
    reason.split_once(": ").map_or(reason, |(head, _)| head)
}

fn gap_groups(parts: &Parts) -> Vec<GapGroup> {
    let mut kinds: BTreeMap<&str, BTreeMap<&str, Vec<&CollectionGap>>> = BTreeMap::new();
    for gap in &parts.collection_gaps {
        kinds
            .entry(&gap.kind)
            .or_default()
            .entry(cause_of(&gap.reason))
            .or_default()
            .push(gap);
    }
    let mut groups: Vec<GapGroup> = kinds
        .into_iter()
        .map(|(kind, causes)| {
            let mut causes: Vec<GapCause> = causes
                .into_iter()
                .filter_map(|(cause, gaps)| {
                    let first = gaps.first()?;
                    Some(GapCause {
                        cause: cause.to_owned(),
                        count: gaps.len(),
                        example_reason: first.reason.clone(),
                        example_locations: first
                            .evidence
                            .iter()
                            .filter_map(|id| parts.locations.get(id))
                            .map(Located::of)
                            .collect(),
                        guidance: (cause == NOT_FOUND).then(|| NOT_FOUND_GUIDANCE.to_owned()),
                    })
                })
                .collect();
            causes.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.cause.cmp(&b.cause)));
            GapGroup {
                kind: kind.to_owned(),
                count: causes.iter().map(|cause| cause.count).sum(),
                causes,
            }
        })
        .collect();
    groups.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.kind.cmp(&b.kind)));
    groups
}

/// The package that a bare import names (`react`, `@scope/pkg`); none for a path.
fn package_of(specifier: &str) -> Option<&str> {
    let first = specifier.chars().next()?;
    if "./~#".contains(first) || specifier.contains(':') {
        return None;
    }
    let mut parts = specifier.split('/');
    let head = parts.next()?;
    if specifier.starts_with('@') {
        let end = head.len() + 1 + parts.next()?.len();
        specifier.get(..end)
    } else {
        Some(head)
    }
}

fn missing_packages(parts: &Parts) -> Option<MissingPackages> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for gap in &parts.collection_gaps {
        if let Some(package) = gap.reason.strip_prefix(UNRESOLVED).and_then(package_of) {
            *counts.entry(package).or_default() += 1;
        }
    }
    let count = counts.values().sum();
    let mut packages: Vec<PackageCount> = counts
        .into_iter()
        .map(|(name, count)| PackageCount {
            name: name.to_owned(),
            count,
        })
        .collect();
    packages.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.cmp(&b.name)));
    (count > 0).then_some(MissingPackages {
        count,
        packages,
        guidance: NOT_INSTALLED_GUIDANCE,
    })
}

static NO_CYCLES: BTreeMap<String, CyclesPart> = BTreeMap::new();

/// A window of one rule as the frame publishes it, with the approval that applies to it.
#[derive(Serialize, schemars::JsonSchema)]
struct WindowRow {
    rule: String,
    id: String,
    cause: String,
    diagnosis: Option<String>,
    action: String,
    locations: Vec<Located>,
    approval: Option<Approval>,
    open: bool,
}

#[derive(Serialize, schemars::JsonSchema)]
struct Approval {
    premise_id: String,
    decided_by: Value,
    authored_by: Value,
    approved_by: String,
    pattern_id: String,
}

/// The windows of one rule and its approval patterns, counted.
#[derive(Serialize, schemars::JsonSchema)]
struct WindowRule {
    rule: String,
    windows: usize,
    open: usize,
    patterns: Vec<PatternRow>,
}

#[derive(Serialize, schemars::JsonSchema)]
struct PatternRow {
    pattern_id: String,
    accepted: usize,
    expected: usize,
}

/// The fields of a published window that this result reads.
#[derive(Deserialize)]
struct PublishedRow {
    id: String,
    cause: String,
    action: String,
    #[serde(default)]
    diagnosis: Option<Value>,
    #[serde(default)]
    evidence: Vec<String>,
    #[serde(default)]
    file: Option<String>,
    #[serde(default)]
    line: Option<i64>,
}

fn window_rows(publication: &RulePublication, places: &BTreeMap<String, Place>) -> Vec<WindowRow> {
    publication
        .windows
        .iter()
        .flat_map(|(rule, rows)| rows.iter().map(move |row| (rule, row)))
        .filter_map(|(rule, row)| {
            let value = serde_json::to_value(row).ok()?;
            let own: PublishedRow = serde_json::from_value(value).ok()?;
            let mut locations: Vec<Located> = own
                .evidence
                .iter()
                .filter_map(|id| places.get(id))
                .map(Located::of)
                .collect();
            if locations.is_empty() {
                if let (Some(path), Some(line)) = (own.file, own.line) {
                    locations.push(Located {
                        path,
                        line,
                        column: None,
                        end_line: None,
                    });
                }
            }
            let approval = row.approval().map(|decision| Approval {
                premise_id: decision.premise_id.clone(),
                decided_by: serde_json::to_value(decision.decided_by).unwrap_or(Value::Null),
                authored_by: serde_json::to_value(decision.authored_by).unwrap_or(Value::Null),
                approved_by: decision.approved_by.clone(),
                pattern_id: decision.pattern_id.clone(),
            });
            Some(WindowRow {
                rule: rule.clone(),
                id: own.id,
                cause: own.cause,
                diagnosis: own
                    .diagnosis
                    .and_then(|word| word.as_str().map(str::to_owned)),
                action: own.action,
                locations,
                open: approval.is_none(),
                approval,
            })
        })
        .collect()
}

fn window_rules(publication: &RulePublication) -> Vec<WindowRule> {
    // A rule counts the windows that it owns and the windows that it reads (`rule_windows`).
    let approved: BTreeMap<String, bool> = publication
        .windows
        .values()
        .flatten()
        .filter_map(|row| {
            let value = serde_json::to_value(row).ok()?;
            let id = value.get("id")?.as_str()?.to_owned();
            Some((id, row.approval().is_some()))
        })
        .collect();
    let rules: std::collections::BTreeSet<&String> = publication
        .windows
        .keys()
        .chain(publication.rule_windows.keys())
        .collect();
    rules
        .into_iter()
        .map(|rule| {
            let (windows, open) = match publication.rule_windows.get(rule) {
                Some(linked) => (
                    linked.count,
                    linked
                        .ids
                        .iter()
                        .filter(|id| !approved.get(id.as_str()).copied().unwrap_or(false))
                        .count(),
                ),
                None => {
                    let rows = publication.windows.get(rule).map_or(&[][..], Vec::as_slice);
                    (
                        rows.len(),
                        rows.iter().filter(|row| row.approval().is_none()).count(),
                    )
                }
            };
            WindowRule {
                rule: rule.clone(),
                windows,
                open,
                patterns: publication
                    .window_patterns
                    .get(rule)
                    .into_iter()
                    .flatten()
                    .map(|(pattern_id, coverage)| PatternRow {
                        pattern_id: pattern_id.clone(),
                        accepted: coverage.accepted.count,
                        expected: coverage.expected,
                    })
                    .collect(),
            }
        })
        .collect()
}

#[cfg(test)]
#[path = "verification_tests.rs"]
mod tests;
