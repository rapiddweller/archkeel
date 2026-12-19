// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Verdict and rule status labels, exit codes, premise views, and open-window action summaries.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{json, Map, Value};

use super::location_index::{opt_text, text_or};
use crate::topology::TargetHolds;

pub(super) struct RuleViewContext<'a> {
    premise_rules: Option<&'a Map<String, Value>>,
    window_links: BTreeMap<String, Vec<String>>,
    window_open_counts: BTreeMap<String, i64>,
    open_windows: BTreeMap<String, String>,
    verif: &'a Map<String, Value>,
}

impl<'a> RuleViewContext<'a> {
    pub(super) fn new(doc: &'a Map<String, Value>, verif: &'a Map<String, Value>) -> Self {
        let open_windows = collect_open_windows(verif);
        Self {
            premise_rules: rule_premises_map(doc),
            window_links: read_window_links(doc, &open_windows),
            window_open_counts: collect_open_counts(verif),
            open_windows,
            verif,
        }
    }
}

pub(super) fn rule_premises_map(doc: &Map<String, Value>) -> Option<&Map<String, Value>> {
    doc.get("premises")?.as_object()
}

fn collect_premise_labels(
    items: &[Value],
    ids: &mut BTreeSet<String>,
    others: &mut BTreeSet<String>,
) {
    for item in items.iter().filter_map(Value::as_object) {
        if let Some(pid) = item
            .get("approval")
            .and_then(Value::as_object)
            .and_then(|a| a.get("premise_id"))
            .and_then(Value::as_str)
        {
            ids.insert(pid.to_owned());
        } else if item.get("kind").and_then(Value::as_str) != Some("approved_window") {
            if let Some(subj) = item.get("subject").and_then(Value::as_str) {
                others.insert(subj.to_owned());
            }
        }
    }
}

pub(super) fn build_verdict_view(
    doc: &Map<String, Value>,
    status: &str,
    holds: Option<&TargetHolds>,
) -> Value {
    let mut base = build_verdict_status_view(doc, status);
    if let (Some(obj), Some(verif)) = (
        base.as_object_mut(),
        doc.get("verification").and_then(Value::as_object),
    ) {
        let mut published = Map::new();
        for key in [
            "access_causes",
            "applied_premises",
            "contract_mode",
            "coverage",
            "gap_breakdown",
            "gap_groups",
            "gaps",
            "premises",
            "related_crossings",
            "rules",
            "shared_window_gap_ids",
            "undecided_accesses",
            "undecided_evidence_ids",
            "unknown",
            "window_rules",
            "windows",
        ] {
            if let Some(val) = verif.get(key) {
                published.insert(key.to_owned(), val.clone());
            }
        }
        // The inventory describes why scope is open. Its completeness is independent of scope.
        if let Some(inventory) = doc.get("scope_holds") {
            published.insert("scope_holds".to_owned(), inventory.clone());
        }
        if !published.is_empty() {
            obj.insert("published".to_owned(), Value::Object(published));
        }
        if let Some(tot) = doc.get("topology").and_then(|t| t.get("total")) {
            obj.insert("topology_total".to_owned(), tot.clone());
        }
        if let Some(holds) = holds {
            obj.insert(
                "target_holds".to_owned(),
                json!({
                    "total": holds.total, "truncated": holds.truncated
                }),
            );
        }
    }
    base
}

fn build_verdict_status_view(doc: &Map<String, Value>, status: &str) -> Value {
    if !matches!(status, "PASS" | "CONDITIONAL_PASS") {
        return view_json(status, &[], None);
    }
    let mut ids: BTreeSet<String> = BTreeSet::new();
    let mut names: BTreeSet<String> = BTreeSet::new();
    for arr in rule_premises_map(doc)
        .into_iter()
        .flat_map(|m| m.values())
        .filter_map(Value::as_array)
    {
        collect_premise_labels(arr, &mut ids, &mut names);
    }
    let mut other = opt_text(doc.get("assuming"));
    if !ids.is_empty() || status == "CONDITIONAL_PASS" {
        other = (!names.is_empty()).then(|| names.into_iter().collect::<Vec<_>>().join(", "));
    }
    let id_vec: Vec<String> = ids.into_iter().collect();
    view_json(status, &id_vec, other.as_deref())
}

pub(super) fn build_rule_view(
    rule: &str,
    kind: &str,
    status: &str,
    ctx: &RuleViewContext<'_>,
) -> Map<String, Value> {
    let mut ids: BTreeSet<String> = BTreeSet::new();
    let mut others: BTreeSet<String> = BTreeSet::new();
    if let Some(arr) = ctx
        .premise_rules
        .and_then(|m| m.get(rule))
        .and_then(Value::as_array)
    {
        collect_premise_labels(arr, &mut ids, &mut others);
    }
    let id_vec: Vec<String> = ids.into_iter().collect();
    let other_str = (!others.is_empty()).then(|| others.into_iter().collect::<Vec<_>>().join(", "));
    let view = view_json(status, &id_vec, other_str.as_deref());
    let mut map = view.as_object().cloned().unwrap_or_default();
    let open_count = ctx.window_open_counts.get(rule).copied().unwrap_or(0);
    map.insert("rule".to_owned(), Value::String(rule.to_owned()));
    map.insert("kind".to_owned(), Value::String(kind.to_owned()));
    map.insert(
        "windows".to_owned(),
        Value::Number((open_count as u64).into()),
    );
    let mut has_win = false;
    let mut fallback_actions: BTreeSet<String> = BTreeSet::new();
    for w in ctx
        .verif
        .get("windows")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
        .filter(|w| w.get("rule").and_then(Value::as_str) == Some(rule))
    {
        has_win = true;
        if w.get("open").and_then(Value::as_bool) == Some(true) {
            if let Some(act) = w.get("action").and_then(Value::as_str) {
                fallback_actions.insert(act.to_owned());
            }
        }
    }
    if open_count > 0 && (status == "UNKNOWN" || (status == "FAIL" && has_win)) {
        let actions: BTreeSet<String> = match ctx.window_links.get(rule) {
            Some(wids) => wids
                .iter()
                .filter_map(|wid| ctx.open_windows.get(wid).cloned())
                .collect(),
            None => fallback_actions,
        };
        if !actions.is_empty() {
            map.insert(
                "reason".to_owned(),
                Value::String(actions.into_iter().collect::<Vec<_>>().join(" ")),
            );
        }
    }
    map
}

pub(super) fn status_exit_code(status: &str) -> i64 {
    match status {
        "PASS" | "CONDITIONAL_PASS" => 0,
        "FAIL" => 1,
        "UNKNOWN" => 3,
        _ => 2,
    }
}

pub(super) fn parse_rule_pair(val: &Value) -> (String, String) {
    match val.as_array() {
        Some(arr) => (text_or(arr.first(), ""), text_or(arr.get(1), "UNKNOWN")),
        None => (String::new(), "UNKNOWN".to_owned()),
    }
}

fn view_json(status: &str, ids: &[String], other: Option<&str>) -> Value {
    let mut label = status_word(status).to_owned();
    if !ids.is_empty() {
        label.push_str(" under premise ");
        label.push_str(&ids.join(", "));
    }
    if let Some(o) = other {
        label.push_str(if ids.is_empty() {
            " under "
        } else {
            "; also under "
        });
        label.push_str(o);
    }
    json!({ "status": status, "label": label, "premise_ids": ids })
}

fn status_word(status: &str) -> &str {
    match status {
        "CONDITIONAL_PASS" => "CONDITIONAL PASS",
        other => other,
    }
}

fn collect_open_windows(verif: &Map<String, Value>) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for w in verif
        .get("windows")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
        .filter(|w| w.get("open").and_then(Value::as_bool) == Some(true))
    {
        if let (Some(id), Some(act)) = (
            w.get("id").and_then(Value::as_str),
            w.get("action").and_then(Value::as_str),
        ) {
            out.insert(id.to_owned(), act.to_owned());
        }
    }
    out
}

fn collect_open_counts(verif: &Map<String, Value>) -> BTreeMap<String, i64> {
    let mut out = BTreeMap::new();
    if let Some(items) = verif.get("window_rules").and_then(Value::as_array) {
        for wr in items.iter().filter_map(Value::as_object) {
            if let (Some(rule), Some(open)) = (
                wr.get("rule").and_then(Value::as_str),
                wr.get("open").and_then(Value::as_i64),
            ) {
                out.insert(rule.to_owned(), open);
            }
        }
    }
    out
}

fn read_window_links(
    doc: &Map<String, Value>,
    open_windows: &BTreeMap<String, String>,
) -> BTreeMap<String, Vec<String>> {
    let mut links = BTreeMap::new();
    if let Some(rw) = doc.get("rule_windows").and_then(Value::as_object) {
        for (rule, item) in rw {
            if let Some(ids) = item.get("ids").and_then(Value::as_array) {
                let valid: Vec<String> = ids
                    .iter()
                    .filter_map(Value::as_str)
                    .filter(|id| open_windows.contains_key(*id))
                    .map(str::to_owned)
                    .collect();
                links.insert(rule.clone(), valid);
            }
        }
    }
    links
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_published_related_crossings() {
        let crossing = json!({
            "consumer": "a", "provider": "b", "binding": "b.f",
            "rules": ["R1", "R2"], "finding_ids": ["F1", "F2"]
        });
        let doc = json!({"verification": {"related_crossings": [crossing.clone()]}});
        let view = build_verdict_view(doc.as_object().unwrap(), "FAIL", None);
        assert_eq!(view["published"]["related_crossings"], json!([crossing]));
        let absent = build_verdict_view(&Map::new(), "FAIL", None);
        assert!(absent.get("published").is_none());
        let empty = json!({"verification": {"related_crossings": []}});
        let view = build_verdict_view(empty.as_object().unwrap(), "FAIL", None);
        assert_eq!(view["published"]["related_crossings"], json!([]));
    }
}
