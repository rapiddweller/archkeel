// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Gap groupings, missing-package summaries, and window rows for verification publication.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::rule_publication::RulePublication;

use super::wire::{CollectionGap, Located, Parts, Place};

/// The collection gaps of one kind, by cause. The cause is the reason up to its first colon.
#[derive(Serialize, schemars::JsonSchema)]
pub(super) struct GapGroup {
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
pub(super) struct MissingPackages {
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
#[derive(Serialize, schemars::JsonSchema)]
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
pub(super) struct WindowRule {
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

pub(super) fn window_rows(
    publication: &RulePublication,
    places: &BTreeMap<String, Place>,
) -> Vec<WindowRow> {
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

pub(super) fn window_rules(publication: &RulePublication) -> Vec<WindowRule> {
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
