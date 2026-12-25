// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Gap groupings, missing-package summaries, and window rows for verification publication.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde_json::Value;

use crate::rule_publication::{AccessConformanceRow, AccessConformanceVerdict, RulePublication};

use super::wire::{AuditRow, CollectionGap, Located, Parts, Place};

/// The collection gaps of one kind, by cause. The cause is the reason up to its first colon.
#[derive(Serialize, ::schemars::JsonSchema)]
pub(super) struct GapGroup {
    kind: String,
    count: usize,
    causes: Vec<GapCause>,
}

#[derive(Serialize, ::schemars::JsonSchema)]
struct GapCause {
    cause: String,
    count: usize,
    example_reason: String,
    example_locations: Vec<Located>,
    guidance: Option<String>,
}

/// The imports of packages that the scan did not find installed, by package name.
#[derive(Serialize, ::schemars::JsonSchema)]
pub(super) struct MissingPackages {
    count: usize,
    packages: Vec<PackageCount>,
    guidance: &'static str,
}

#[derive(Serialize, ::schemars::JsonSchema)]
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

pub(super) fn gap_groups(parts: &Parts) -> Vec<GapGroup> {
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

pub(super) fn missing_packages(parts: &Parts) -> Option<MissingPackages> {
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

/// A window of one rule as the frame publishes it, with the approval that applies to it.
#[derive(Serialize, ::schemars::JsonSchema)]
pub(super) struct WindowRow {
    rule: String,
    id: String,
    cause: String,
    diagnosis: Option<String>,
    action: String,
    locations: Vec<Located>,
    approval: Option<Approval>,
    open: bool,
}

impl WindowRow {
    pub(super) fn site(&self) -> ((&str, &str), &[Located]) {
        ((&self.rule, &self.id), &self.locations)
    }
}

#[derive(Serialize, ::schemars::JsonSchema)]
struct Approval {
    premise_id: String,
    decided_by: Value,
    authored_by: Value,
    approved_by: String,
    pattern_id: String,
}

/// The windows of one rule and its approval patterns, counted.
#[derive(Serialize, ::schemars::JsonSchema)]
pub(super) struct WindowRule {
    rule: String,
    windows: usize,
    open: usize,
    patterns: Vec<PatternRow>,
}

#[derive(Serialize, ::schemars::JsonSchema)]
struct PatternRow {
    pattern_id: String,
    accepted: usize,
    expected: usize,
}

pub(super) fn window_rows(
    publication: &RulePublication,
    places: &BTreeMap<String, Place>,
) -> Vec<WindowRow> {
    publication
        .windows
        .iter()
        .flat_map(|(rule, rows)| rows.iter().map(move |row| (rule, row)))
        .map(|(rule, row)| {
            let own = &row.observed;
            let mut locations: Vec<Located> = own
                .evidence
                .iter()
                .filter_map(|id| places.get(id))
                .map(Located::of)
                .collect();
            if locations.is_empty() {
                if let (Some(path), Some(line)) = (own.file.as_ref(), own.line) {
                    locations.push(Located {
                        path: path.clone(),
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
            WindowRow {
                rule: rule.clone(),
                id: own.id.clone(),
                cause: own.cause.clone(),
                diagnosis: own.diagnosis_word().map(str::to_owned),
                action: own.action.to_owned(),
                locations,
                open: approval.is_none(),
                approval,
            }
        })
        .collect()
}

pub(super) fn window_rules(publication: &RulePublication) -> Vec<WindowRule> {
    // A rule counts the windows that it owns and the windows that it reads (`rule_windows`).
    let approved: BTreeMap<String, bool> = publication
        .windows
        .values()
        .flatten()
        .map(|row| (row.observed.id.clone(), row.approval().is_some()))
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

pub(super) type GapLinks<'a> = BTreeMap<&'a String, BTreeSet<&'a String>>;

/// Link only IDs that the rule holds, owns or reads. One gap can affect several rules.
pub(super) fn gap_links<'a>(
    publication: &'a RulePublication,
    parts: &Parts,
) -> (GapLinks<'a>, usize) {
    let mut links = GapLinks::new();
    for (rule, windows) in &publication.windows {
        for window in windows {
            links.entry(&window.observed.id).or_default().insert(rule);
        }
    }
    let shared = parts
        .collection_gaps
        .iter()
        .map(|gap| &gap.id)
        .filter(|id| links.contains_key(*id))
        .collect::<BTreeSet<_>>()
        .len();
    for (rule, windows) in &publication.rule_windows {
        for id in &windows.ids {
            links.entry(id).or_default().insert(rule);
        }
    }
    for (rule, holds) in &publication.rule_holds {
        for id in holds.iter().flat_map(|hold| &hold.gap_ids) {
            links.entry(id).or_default().insert(rule);
        }
    }
    (links, shared)
}

/// The action of the first audit row whose gap holds the rule. A listed window that holds nothing comes last.
pub(super) fn first_action(
    publication: &RulePublication,
    audit: &[&AuditRow],
    rule: &str,
) -> Option<String> {
    let holds = publication.rule_holds.get(rule).into_iter().flatten();
    let holding: BTreeSet<_> = holds.flat_map(|hold| &hold.gap_ids).collect();
    let rows = || audit.iter().filter(|row| row.rule == rule);
    rows()
        .find(|row| row.id.as_ref().is_some_and(|id| holding.contains(id)))
        .or_else(|| rows().next())
        .map(|row| row.first_action.clone())
}

#[derive(Serialize, ::schemars::JsonSchema)]
pub(super) struct AccessCause {
    count: usize,
    example: AccessConformanceRow,
    locations: Vec<Located>,
}

pub(super) fn access_causes(
    publication: &RulePublication,
    places: &BTreeMap<String, Place>,
) -> (Vec<AccessCause>, usize, usize) {
    let mut causes = BTreeMap::new();
    let mut evidence = BTreeSet::new();
    let mut total = 0;
    for row in &publication.access_decisions {
        if row.verdict != AccessConformanceVerdict::Undecided {
            continue;
        }
        total += 1;
        evidence.extend(&row.evidence);
        let cause = causes
            .entry((&row.rule, row.reason.as_deref().map(cause_of)))
            .or_insert_with(|| AccessCause {
                count: 0,
                example: row.clone(),
                locations: Vec::new(),
            });
        if cause.locations.is_empty() {
            cause.locations.extend(
                row.evidence
                    .iter()
                    .filter_map(|id| places.get(id))
                    .map(Located::of),
            );
            if cause.count > 0 && !cause.locations.is_empty() {
                cause.example = row.clone();
            }
        }
        cause.count += 1;
    }
    let groups = causes.into_iter().map(|((_, category), mut group)| {
        group.example.reason = category.map(str::to_owned);
        group
    });
    (groups.collect(), total, evidence.len())
}

/// A single crossing can violate several rules. Keep the original rows for
/// evidence, guidance and verdicts. Never join by location or by a partial overlap.
#[derive(Serialize, ::schemars::JsonSchema)]
pub(super) struct Crossing {
    consumer: String,
    provider: String,
    binding: String,
    rules: BTreeSet<String>,
    finding_ids: Vec<String>,
}

pub(super) fn crossings(findings: &[super::Finding]) -> Vec<Crossing> {
    let mut groups = BTreeMap::new();
    for row in findings {
        let (Some(consumer), Some(provider), Some(binding), Some(facts), Some(id)) = (
            &row.source_component,
            &row.target_component,
            &row.observed_binding,
            &row.fact_ids,
            &row.id,
        ) else {
            continue;
        };
        if facts.is_empty() || binding.is_empty() || consumer == provider {
            continue;
        }
        let key = (
            consumer,
            provider,
            &row.source,
            &row.target,
            binding,
            facts.iter().collect::<BTreeSet<_>>(),
            row.evidence.iter().collect::<BTreeSet<_>>(),
        );
        let group = groups.entry(key).or_insert_with(|| Crossing {
            consumer: consumer.clone(),
            provider: provider.clone(),
            binding: binding.clone(),
            rules: BTreeSet::new(),
            finding_ids: Vec::new(),
        });
        group.rules.insert(row.rule.clone());
        group.finding_ids.push(id.clone());
    }
    groups
        .into_values()
        .filter(|group| group.rules.len() > 1 && group.rules.len() == group.finding_ids.len())
        .collect()
}
