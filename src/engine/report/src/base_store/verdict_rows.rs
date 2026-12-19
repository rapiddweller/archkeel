// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Projection of Verification summary, rule rationales, rule verdicts, holds, limitations, and access conformance.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_store::{
    BaseTables, LimitationRow, RationaleRow, RuleHoldRow, RuleVerdictRow, VerificationSummaryRow,
};
use serde_json::{json, Map, Value};

use super::finding_rows::{populate_gaps, populate_violations};
use super::location_index::{compact_json, opt_text, text_or};
use super::window_rows::populate_access_conformance;

pub(crate) fn populate_verdict_and_findings(
    doc: &Map<String, Value>,
    tables: &mut BaseTables,
    extra_site_digests: &mut BTreeMap<String, String>,
    site_paths: &mut Vec<(String, i64)>,
) -> Result<(), String> {
    let Some(verif) = doc.get("verification").and_then(Value::as_object) else {
        return Err("the core frame has no canonical verification".to_owned());
    };
    let locations = doc.get("locations").and_then(Value::as_object);
    let topology = doc.get("topology").and_then(Value::as_object);

    tables.verification_summary = Some(build_verification_summary(doc, verif, topology)?);
    populate_rationales(doc, &mut tables.rationale);
    let rule_kinds = populate_rule_verdicts_and_holds(doc, verif, tables)?;
    populate_violations(
        doc,
        verif,
        topology,
        &rule_kinds,
        &mut tables.violation,
        extra_site_digests,
        site_paths,
    )?;
    populate_gaps(
        doc,
        verif,
        locations,
        &mut tables.gap,
        &mut tables.gap_location,
    )?;
    populate_limitations(doc, &mut tables.limitation)?;
    populate_access_conformance(verif, locations, &mut tables.access_conformance, site_paths)?;
    Ok(())
}

pub(crate) fn populate_limitations(
    doc: &Map<String, Value>,
    out: &mut Vec<LimitationRow>,
) -> Result<(), String> {
    let Some(items) = doc.get("limitations").and_then(Value::as_array) else {
        return Ok(());
    };
    for (idx, item) in items.iter().enumerate() {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let evidence_ids = obj
            .get("evidence_ids")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        out.push(LimitationRow {
            seq: i64::try_from(idx).unwrap_or(i64::MAX),
            producer: text_or(obj.get("producer"), ""),
            cause: text_or(obj.get("cause"), ""),
            producer_version: text_or(obj.get("producer_version"), ""),
            reason: text_or(obj.get("reason"), ""),
            code: opt_text(obj.get("code")),
            file: opt_text(obj.get("file")),
            line: obj.get("line").and_then(Value::as_i64),
            col: obj
                .get("col")
                .or_else(|| obj.get("column"))
                .and_then(Value::as_i64),
            evidence_ids_json: compact_json(&evidence_ids)?,
        });
    }
    Ok(())
}

fn build_verification_summary(
    doc: &Map<String, Value>,
    verif: &Map<String, Value>,
    topology: Option<&Map<String, Value>>,
) -> Result<VerificationSummaryRow, String> {
    let status = text_or(verif.get("status").or_else(|| doc.get("status")), "UNKNOWN");
    let counts = verif.get("counts").and_then(Value::as_object);
    let count_pass = count_of(counts, "PASS");
    let count_fail = count_of(counts, "FAIL");
    let count_unknown = count_of(counts, "UNKNOWN");
    let count_cp = count_of(counts, "CONDITIONAL_PASS");
    let exit_code = status_exit_code(&status);
    let view = build_verdict_view(doc, &status);
    let scope = opt_text(verif.get("scope").or_else(|| doc.get("scope")));
    let scope_holds = scope.as_deref().map(|s| s == "complete");
    let eng_unavail = doc
        .get("engineering_unavailable")
        .filter(|v| !v.is_null())
        .map(compact_json)
        .transpose()?;
    let missing_pkgs = verif
        .get("missing_packages")
        .filter(|v| !v.is_null())
        .map(compact_json)
        .transpose()?;

    Ok(VerificationSummaryRow {
        kind: text_or(verif.get("kind"), "current"),
        mode: text_or(
            verif.get("mode").or_else(|| doc.get("mode")),
            "verification",
        ),
        status,
        exit_code,
        scope,
        scope_holds,
        premise: opt_text(verif.get("assumption").or_else(|| doc.get("premise"))),
        engineering_unavailable: eng_unavail,
        declared_rules_count: verif.get("declared_rules_count").and_then(Value::as_i64),
        builtin_checks_count: verif.get("builtin_checks_count").and_then(Value::as_i64),
        evaluated_rules_count: verif.get("evaluated_rules_count").and_then(Value::as_i64),
        rules_violated: count_fail,
        unknown_rules: count_unknown,
        findings_count: verif
            .get("findings_count")
            .and_then(Value::as_i64)
            .unwrap_or(0),
        gaps_count: verif.get("gaps_count").and_then(Value::as_i64).unwrap_or(0),
        count_pass,
        count_fail,
        count_unknown,
        count_conditional_pass: count_cp,
        complete: topology
            .and_then(|t| t.get("complete"))
            .and_then(Value::as_bool),
        truncated: topology
            .and_then(|t| t.get("truncated"))
            .and_then(Value::as_bool),
        total: topology
            .and_then(|t| t.get("total"))
            .and_then(Value::as_i64),
        observed_only: Some(false),
        missing_packages_json: missing_pkgs,
        verdict_view_json: Some(compact_json(&view)?),
    })
}

fn populate_rationales(doc: &Map<String, Value>, out: &mut Vec<RationaleRow>) {
    if let Some(map) = doc.get("rule_rationales").and_then(Value::as_object) {
        for (rule, text) in map {
            if let Some(t) = text.as_str() {
                out.push(RationaleRow {
                    rule: rule.clone(),
                    text: t.to_owned(),
                });
            }
        }
    }
}

struct RuleViewContext<'a> {
    premise_rules: Option<&'a Map<String, Value>>,
    window_links: BTreeMap<String, Vec<String>>,
    window_open_counts: BTreeMap<String, i64>,
    open_windows: BTreeMap<String, String>,
    verif: &'a Map<String, Value>,
}

fn populate_rule_verdicts_and_holds(
    doc: &Map<String, Value>,
    verif: &Map<String, Value>,
    tables: &mut BaseTables,
) -> Result<BTreeMap<String, String>, String> {
    let mut rule_kinds = BTreeMap::new();
    let explained = doc.get("explained").and_then(Value::as_object);
    let declared_reach = doc
        .get("fail_from_declared_reach")
        .and_then(Value::as_object);
    let open_windows = collect_open_windows(verif);
    let ctx = RuleViewContext {
        premise_rules: rule_premises_map(doc),
        window_links: read_window_links(doc, &open_windows),
        window_open_counts: collect_open_counts(verif),
        open_windows,
        verif,
    };
    for (rule, tuple_val) in doc
        .get("rules")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        let (kind, status) = parse_rule_pair(tuple_val);
        rule_kinds.insert(rule.clone(), kind.clone());
        let view = build_rule_view(rule, &kind, &status, &ctx);
        let why = explained.and_then(|m| opt_text(m.get(rule)));
        let reach = declared_reach
            .and_then(|m| m.get(rule))
            .filter(|v| !v.is_null())
            .map(compact_json)
            .transpose()?;
        tables.rule_verdict.push(RuleVerdictRow {
            id: rule.clone(),
            kind,
            status,
            reason: opt_text(view.get("reason")),
            why_undecided: why,
            fail_from_declared_reach_json: reach,
            body_json: compact_json(&view)?,
        });
    }
    for (rule, items) in doc
        .get("rule_holds")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        for (seq, hold) in items.as_array().into_iter().flatten().enumerate() {
            let Some(obj) = hold.as_object() else {
                continue;
            };
            let gap_ids = obj
                .get("gap_ids")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let total = i64::try_from(gap_ids.len()).unwrap_or(i64::MAX);
            tables.rule_hold.push(RuleHoldRow {
                rule: rule.clone(),
                seq: i64::try_from(seq).unwrap_or(i64::MAX),
                cause: text_or(obj.get("kind"), "other"),
                detail: opt_text(obj.get("reason")),
                gap_ids_json: compact_json(&gap_ids)?,
                gap_ids_total: total,
            });
        }
    }
    Ok(rule_kinds)
}

pub(crate) fn rule_premises_map(doc: &Map<String, Value>) -> Option<&Map<String, Value>> {
    let premises = doc.get("premises")?.as_object()?;
    premises
        .get("rules")
        .and_then(Value::as_object)
        .or(Some(premises))
}

pub(crate) fn collect_premise_labels(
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

fn build_verdict_view(doc: &Map<String, Value>, status: &str) -> Value {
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

fn build_rule_view(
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

fn status_exit_code(status: &str) -> i64 {
    match status {
        "PASS" | "CONDITIONAL_PASS" => 0,
        "FAIL" => 1,
        "UNKNOWN" => 3,
        _ => 2,
    }
}

fn count_of(counts: Option<&Map<String, Value>>, key: &str) -> i64 {
    counts
        .and_then(|c| c.get(key))
        .and_then(Value::as_i64)
        .unwrap_or(0)
}

fn parse_rule_pair(val: &Value) -> (String, String) {
    match val.as_array() {
        Some(arr) => (text_or(arr.first(), ""), text_or(arr.get(1), "UNKNOWN")),
        None => (String::new(), "UNKNOWN".to_owned()),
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
    fn approved_premises_and_declared_reach_populate_verdict_views_and_rule_rows() {
        let doc: Map<String, Value> = serde_json::from_value(json!({
            "status": "CONDITIONAL_PASS",
            "rules": { "R1": ["architecture", "CONDITIONAL_PASS"], "R2": ["architecture", "FAIL"] },
            "premises": { "rules": { "R1": [
                { "kind": "approved_window", "subject": "P1", "approval": { "premise_id": "P1", "decided_by": "architect" } },
                { "kind": "exact_source", "subject": "mod.allow" }
            ] } },
            "fail_from_declared_reach": { "R2": ["D-1"] },
            "verification": { "counts": { "PASS": 0, "FAIL": 1, "UNKNOWN": 0, "CONDITIONAL_PASS": 1 }, "findings": [], "unknown": [] }
        })).expect("doc");
        let (mut tables, mut extra, mut paths) =
            (BaseTables::default(), BTreeMap::new(), Vec::new());
        populate_verdict_and_findings(&doc, &mut tables, &mut extra, &mut paths).expect("ok");
        let raw = tables
            .verification_summary
            .as_ref()
            .and_then(|s| s.verdict_view_json.as_deref())
            .expect("view");
        let v_view: Value = serde_json::from_str(raw).expect("json");
        assert_eq!(v_view["premise_ids"], json!(["P1"]));
        assert!(v_view["label"]
            .as_str()
            .unwrap_or("")
            .contains("under premise P1; also under mod.allow"));
        let r2 = tables
            .rule_verdict
            .iter()
            .find(|r| r.id == "R2")
            .expect("R2");
        assert_eq!(
            r2.fail_from_declared_reach_json.as_deref(),
            Some(r#"["D-1"]"#)
        );
    }
}
